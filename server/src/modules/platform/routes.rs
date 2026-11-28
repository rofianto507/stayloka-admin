use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::password,
    error::ApiError,
    http::{AppState, ValidJson},
    modules::platform::{repo, service},
    tenancy::{Role, TenantScope, path_id},
};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PropertyResponse {
    pub id: Uuid,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub timezone: String,
    pub role: Role,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePropertyRequest {
    #[validate(length(
        min = 1,
        max = 160,
        message = "Nama properti harus 1 sampai 160 karakter."
    ))]
    pub name: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberResponse {
    pub membership_id: Uuid,
    pub email: String,
    pub role: String,
    pub organization_wide: bool,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddMemberRequest {
    #[validate(email(message = "Format email belum benar."), length(max = 254))]
    pub email: String,
    /// Hanya dipakai jika akun belum ada.
    #[validate(length(
        min = "password::MIN_LENGTH",
        max = "password::MAX_LENGTH",
        message = "Kata sandi harus 10 sampai 128 karakter."
    ))]
    pub password: String,
    pub role: Role,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatedResponse {
    pub id: Uuid,
}

async fn load_property(
    state: &AppState,
    scope: &TenantScope,
) -> Result<Json<PropertyResponse>, ApiError> {
    let p = repo::get_property(&state.pool, scope)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(PropertyResponse {
        id: p.id,
        name: p.name,
        kind: p.kind,
        timezone: p.timezone,
        role: scope.role(),
    }))
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = PropertyResponse), (status = 401), (status = 404)))]
async fn get_property(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<PropertyResponse>, ApiError> {
    load_property(&state, &scope).await
}

#[utoipa::path(patch, path = "/api/v1/properties/{property_id}",
    params(("property_id" = Uuid, Path)), request_body = UpdatePropertyRequest,
    responses((status = 200, body = PropertyResponse), (status = 403), (status = 404), (status = 422)))]
async fn update_property(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<UpdatePropertyRequest>,
) -> Result<Json<PropertyResponse>, ApiError> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(ApiError::Validation("Nama properti belum diisi.".into()));
    }
    service::rename_property(&state.pool, &scope, name).await?;
    load_property(&state, &scope).await
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/users",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [MemberResponse]), (status = 403), (status = 404)))]
async fn list_members(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<MemberResponse>>, ApiError> {
    scope.require(Role::Owner)?;
    let members = repo::list_members(&state.pool, &scope).await?;
    Ok(Json(
        members
            .into_iter()
            .map(|m| MemberResponse {
                membership_id: m.membership_id,
                email: m.email,
                role: m.role,
                organization_wide: m.organization_wide,
            })
            .collect(),
    ))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/users",
    params(("property_id" = Uuid, Path)), request_body = AddMemberRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404),
              (status = 409), (status = 422)))]
async fn add_member(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<AddMemberRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id =
        service::add_member(&state.pool, &scope, &body.email, body.password, body.role).await?;
    Ok((StatusCode::CREATED, Json(CreatedResponse { id })))
}

#[utoipa::path(delete, path = "/api/v1/properties/{property_id}/users/{membership_id}",
    params(("property_id" = Uuid, Path), ("membership_id" = Uuid, Path)),
    responses((status = 204), (status = 403), (status = 404), (status = 409)))]
async fn remove_member(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
) -> Result<StatusCode, ApiError> {
    let membership_id = path_id(&params, "membership_id")?;
    service::remove_member(&state.pool, &scope, membership_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_property, update_property))
        .routes(routes!(list_members, add_member))
        .routes(routes!(remove_member))
}
