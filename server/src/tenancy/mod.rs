//! Isolasi tenant. Database tidak punya Row-Level Security, jadi semua akses data
//! properti harus lewat `TenantScope`.

mod repo;

use std::collections::HashMap;

use axum::{
    extract::{FromRequestParts, Path},
    http::request::Parts,
};
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    audit,
    auth::{AuthUser, repo::SessionUser},
    error::ApiError,
    http::AppState,
};

/// Urutan varian menentukan tingkat hak: makin bawah makin tinggi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Staff,
    Admin,
    Owner,
    SuperAdmin,
}

impl Role {
    /// Peran yang tersimpan di tabel `memberships`.
    pub fn from_membership(value: &str) -> Option<Self> {
        match value {
            "staff" => Some(Self::Staff),
            "admin" => Some(Self::Admin),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Staff => "staff",
            Self::Admin => "admin",
            Self::Owner => "owner",
            Self::SuperAdmin => "super_admin",
        }
    }
}

/// Bukti bahwa pengguna boleh mengakses satu properti.
///
/// Field sengaja privat: satu-satunya cara membuatnya adalah lewat extractor di
/// bawah, setelah membership diperiksa. Semua fungsi repository data properti
/// wajib menerimanya dan memakai `property_id()` di klausa WHERE.
#[derive(Debug)]
pub struct TenantScope {
    property_id: Uuid,
    organization_id: Uuid,
    user_id: Uuid,
    role: Role,
}

impl TenantScope {
    pub fn property_id(&self) -> Uuid {
        self.property_id
    }

    pub fn organization_id(&self) -> Uuid {
        self.organization_id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn role(&self) -> Role {
        self.role
    }

    /// Entri audit untuk aksi pengguna ini pada properti ini.
    pub fn audit<'a>(
        &self,
        action: &'a str,
        entity: &'a str,
        entity_id: Uuid,
        detail: Option<serde_json::Value>,
    ) -> audit::Entry<'a> {
        audit::Entry {
            organization_id: Some(self.organization_id),
            property_id: Some(self.property_id),
            actor_user_id: Some(self.user_id),
            action,
            entity,
            entity_id: Some(entity_id),
            detail,
        }
    }

    /// 403 jika peran kurang. Pengguna tanpa membership sudah ditolak 404 lebih dulu.
    pub fn require(&self, minimum: Role) -> Result<(), ApiError> {
        if self.role >= minimum {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        }
    }
}

/// Mengambil UUID dari path. Nilai yang tidak valid dianggap tidak ditemukan.
pub fn path_id(params: &HashMap<String, String>, name: &str) -> Result<Uuid, ApiError> {
    params
        .get(name)
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or(ApiError::NotFound)
}

impl FromRequestParts<AppState> for TenantScope {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::NotFound)?;
        let property_id = path_id(&params, "property_id")?;

        let access = repo::find_access(&state.pool, user.id, property_id)
            .await?
            .ok_or(ApiError::NotFound)?;

        let role = if user.is_platform_admin {
            Role::SuperAdmin
        } else {
            access
                .membership_roles
                .iter()
                .filter_map(|r| Role::from_membership(r))
                .max()
                .ok_or(ApiError::NotFound)?
        };

        Ok(TenantScope {
            property_id,
            organization_id: access.organization_id,
            user_id: user.id,
            role,
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccessibleProperty {
    pub id: Uuid,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub organization_name: String,
    pub role: Role,
}

/// Daftar properti milik pengguna, satu baris per properti dengan peran tertinggi.
pub async fn accessible_properties(
    pool: &MySqlPool,
    user: &SessionUser,
) -> Result<Vec<AccessibleProperty>, sqlx::Error> {
    let rows = if user.is_platform_admin {
        repo::list_all_properties(pool).await?
    } else {
        repo::list_member_properties(pool, user.id).await?
    };

    let mut result: Vec<AccessibleProperty> = Vec::new();
    for row in rows {
        let role = if user.is_platform_admin {
            Role::SuperAdmin
        } else {
            match Role::from_membership(&row.role) {
                Some(role) => role,
                None => continue,
            }
        };
        // Baris sudah diurutkan per properti, jadi duplikat selalu bersebelahan.
        match result.last_mut() {
            Some(last) if last.id == row.id => last.role = last.role.max(role),
            _ => result.push(AccessibleProperty {
                id: row.id,
                name: row.name,
                kind: row.kind,
                organization_name: row.organization_name,
                role,
            }),
        }
    }
    Ok(result)
}
