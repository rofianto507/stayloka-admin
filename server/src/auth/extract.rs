use axum::{extract::FromRequestParts, http::request::Parts};
use tower_cookies::Cookies;

use crate::{
    auth::{repo, service},
    error::ApiError,
    http::AppState,
};

pub const SESSION_COOKIE: &str = "stayloka_session";

/// Pengguna CMS dengan sesi yang masih berlaku.
pub struct AuthUser(pub repo::SessionUser);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let cookies = Cookies::from_request_parts(parts, state)
            .await
            .map_err(|(_, e)| ApiError::Internal(e.to_string()))?;
        let token = cookies.get(SESSION_COOKIE).ok_or(ApiError::Unauthorized)?;
        repo::find_session_user(&state.pool, &service::token_hash(token.value()))
            .await?
            .map(AuthUser)
            .ok_or(ApiError::Unauthorized)
    }
}
