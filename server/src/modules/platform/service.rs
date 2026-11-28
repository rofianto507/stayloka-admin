use serde_json::json;
use sqlx::MySqlPool;
use uuid::Uuid;

use crate::{
    audit,
    auth::{password, repo as auth_repo, service::normalize_email},
    error::ApiError,
    modules::platform::repo,
    tenancy::{Role, TenantScope},
};

pub async fn rename_property(
    pool: &MySqlPool,
    scope: &TenantScope,
    name: &str,
) -> Result<(), ApiError> {
    scope.require(Role::Admin)?;
    let mut tx = pool.begin().await?;
    repo::rename_property(&mut tx, scope, name).await?;
    audit::insert(
        &mut tx,
        scope.audit(
            "property.rename",
            "property",
            scope.property_id(),
            Some(json!({ "name": name })),
        ),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Jika email sudah punya akun, hanya membership yang ditambahkan.
/// Kata sandi akun lama tidak pernah diubah dari sini.
pub async fn add_member(
    pool: &MySqlPool,
    scope: &TenantScope,
    email: &str,
    password: String,
    role: Role,
) -> Result<Uuid, ApiError> {
    scope.require(Role::Owner)?;
    if role == Role::SuperAdmin {
        return Err(ApiError::Validation("Peran tidak dikenal.".into()));
    }
    let email = normalize_email(email);
    // Hash dihitung selalu, agar waktu respons tidak membedakan email lama dan baru.
    let password_hash = password::hash(password).await?;

    let mut tx = pool.begin().await?;
    let user_id = match repo::find_user_id(&mut tx, &email).await? {
        Some(id) => id,
        None => auth_repo::insert_user(&mut tx, &email, &password_hash, false)
            .await
            .map_err(already_exists)?,
    };
    let membership_id = repo::add_member(&mut tx, scope, user_id, role)
        .await
        .map_err(already_exists)?;
    audit::insert(
        &mut tx,
        scope.audit(
            "member.add",
            "membership",
            membership_id,
            Some(json!({ "role": role.as_str() })),
        ),
    )
    .await?;
    tx.commit().await?;
    Ok(membership_id)
}

fn already_exists(error: sqlx::Error) -> ApiError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => {
            ApiError::Conflict("Pengguna ini sudah terdaftar di properti.".into())
        }
        _ => ApiError::Database(error),
    }
}

pub async fn remove_member(
    pool: &MySqlPool,
    scope: &TenantScope,
    membership_id: Uuid,
) -> Result<(), ApiError> {
    scope.require(Role::Owner)?;
    let mut tx = pool.begin().await?;
    let user_id = repo::find_property_member_user(&mut tx, scope, membership_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if user_id == scope.user_id() {
        return Err(ApiError::Conflict(
            "Anda tidak bisa mencabut akses Anda sendiri.".into(),
        ));
    }
    repo::delete_property_member(&mut tx, scope, membership_id).await?;
    audit::insert(
        &mut tx,
        scope.audit("member.remove", "membership", membership_id, None),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Provisioning lewat CLI.
// ---------------------------------------------------------------------------

pub async fn create_platform_admin(
    pool: &MySqlPool,
    email: &str,
    password: String,
) -> Result<Uuid, ApiError> {
    check_new_password(&password)?;
    let hash = password::hash(password).await?;
    let mut tx = pool.begin().await?;
    let id = auth_repo::insert_user(&mut tx, &normalize_email(email), &hash, true)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => {
                ApiError::Conflict("Email ini sudah dipakai.".into())
            }
            _ => ApiError::Database(e),
        })?;
    audit::insert(
        &mut tx,
        audit::Entry {
            organization_id: None,
            property_id: None,
            actor_user_id: None,
            action: "platform_admin.create",
            entity: "user",
            entity_id: Some(id),
            detail: None,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// Sementara lewat CLI sampai halaman super admin dibuat.
pub async fn add_subscription(
    pool: &MySqlPool,
    property_id: Uuid,
    tv_quota: u32,
    days: u32,
) -> Result<Uuid, ApiError> {
    let mut tx = pool.begin().await?;
    let id = repo::insert_subscription(&mut tx, property_id, "manual", tv_quota, days, "active")
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => ApiError::NotFound,
            _ => ApiError::Database(e),
        })?;
    tx.commit().await?;
    Ok(id)
}

/// Data contoh untuk pengembangan lokal: satu organisasi, properti, dan owner.
pub async fn seed_demo(
    pool: &MySqlPool,
    owner_email: &str,
    password: String,
) -> Result<Uuid, ApiError> {
    check_new_password(&password)?;
    let email = normalize_email(owner_email);
    let hash = password::hash(password).await?;
    let mut tx = pool.begin().await?;
    if repo::find_user_id(&mut tx, &email).await?.is_some() {
        return Err(ApiError::Conflict("Email ini sudah dipakai.".into()));
    }
    let organization_id = repo::insert_organization(&mut tx, "Organisasi Contoh").await?;
    let property_id =
        repo::insert_property(&mut tx, organization_id, "Hotel Contoh", "hotel").await?;
    let user_id = auth_repo::insert_user(&mut tx, &email, &hash, false).await?;
    repo::insert_subscription(&mut tx, property_id, "demo", 5, 30, "trial").await?;
    repo::insert_membership(
        &mut tx,
        user_id,
        organization_id,
        Some(property_id),
        Role::Owner,
    )
    .await?;
    tx.commit().await?;
    Ok(property_id)
}

fn check_new_password(password: &str) -> Result<(), ApiError> {
    let length = password.chars().count() as u64;
    if (password::MIN_LENGTH..=password::MAX_LENGTH).contains(&length) {
        Ok(())
    } else {
        Err(ApiError::Validation(format!(
            "Kata sandi harus {} sampai {} karakter.",
            password::MIN_LENGTH,
            password::MAX_LENGTH
        )))
    }
}
