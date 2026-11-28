//! Autentikasi TV. TV tidak pernah mengirim `property_id` atau `room_id`;
//! keduanya diambil dari token.

use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use uuid::Uuid;

use crate::{
    auth::service::token_hash, error::ApiError, http::AppState, modules::devices::tv_repo,
};

/// Padanan `TenantScope` untuk TV: field privat, hanya extractor yang membuatnya.
pub struct DeviceScope {
    property_id: Uuid,
    room_id: Uuid,
    device_id: Uuid,
    token_hash: Vec<u8>,
}

impl DeviceScope {
    pub fn property_id(&self) -> Uuid {
        self.property_id
    }

    pub fn room_id(&self) -> Uuid {
        self.room_id
    }

    pub fn device_id(&self) -> Uuid {
        self.device_id
    }

    pub fn token_hash(&self) -> &[u8] {
        &self.token_hash
    }
}

impl FromRequestParts<AppState> for DeviceScope {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or(ApiError::Unauthorized)?;
        let hash = token_hash(token);
        let device = tv_repo::find_by_token(&state.pool, &hash)
            .await?
            .ok_or(ApiError::Unauthorized)?;
        // Hanya `device_revoked` yang membuat TV menghapus token dan datanya.
        if device.status != "active" {
            return Err(ApiError::DeviceRevoked);
        }
        Ok(DeviceScope {
            property_id: device.property_id,
            room_id: device.room_id,
            device_id: device.id,
            token_hash: hash,
        })
    }
}
