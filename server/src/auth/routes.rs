use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use tower_cookies::{Cookie, Cookies, cookie::SameSite, cookie::time::Duration};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::{AuthUser, extract::SESSION_COOKIE, password, repo, service},
    error::ApiError,
    http::{AppState, ValidJson},
    tenancy,
};

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    #[validate(length(min = 3, max = 254, message = "Isi email Anda."))]
    pub email: String,
    #[validate(length(
        min = 1,
        max = "password::MAX_LENGTH",
        message = "Isi kata sandi Anda."
    ))]
    pub password: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MeResponse {
    pub id: Uuid,
    pub email: String,
    pub is_platform_admin: bool,
    pub properties: Vec<tenancy::AccessibleProperty>,
}

fn session_cookie(value: String) -> Cookie<'static> {
    Cookie::build((SESSION_COOKIE, value))
        .path("/")
        .http_only(true)
        .secure(true)
        .same_site(SameSite::Lax)
        .build()
}

#[utoipa::path(post, path = "/api/v1/auth/login", request_body = LoginRequest,
    responses((status = 204), (status = 401), (status = 422)))]
async fn login(
    State(state): State<AppState>,
    cookies: Cookies,
    ValidJson(body): ValidJson<LoginRequest>,
) -> Result<StatusCode, ApiError> {
    let token = service::login(&state.pool, &body.email, body.password).await?;
    let mut cookie = session_cookie(token);
    cookie.set_max_age(Duration::seconds(service::SESSION_TTL_SECONDS));
    cookies.add(cookie);
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/v1/auth/logout", responses((status = 204)))]
async fn logout(State(state): State<AppState>, cookies: Cookies) -> Result<StatusCode, ApiError> {
    if let Some(cookie) = cookies.get(SESSION_COOKIE) {
        repo::revoke_session(&state.pool, &service::token_hash(cookie.value())).await?;
        cookies.remove(session_cookie(String::new()));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/v1/me",
    responses((status = 200, body = MeResponse), (status = 401)))]
async fn me(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<Json<MeResponse>, ApiError> {
    let properties = tenancy::accessible_properties(&state.pool, &user).await?;
    Ok(Json(MeResponse {
        id: user.id,
        email: user.email,
        is_platform_admin: user.is_platform_admin,
        properties,
    }))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(login))
        .routes(routes!(logout))
        .routes(routes!(me))
}
