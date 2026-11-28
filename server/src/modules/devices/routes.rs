use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;
use validator::Validate;

use crate::{
    error::ApiError,
    http::{AppState, ValidJson},
    modules::{
        devices::{repo, service, tv_service},
        platform::routes::CreatedResponse,
    },
    tenancy::{TenantScope, path_id},
};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeviceResponse {
    pub id: Uuid,
    pub room_id: Uuid,
    pub room_number: String,
    pub brand: Option<String>,
    pub model: Option<String>,
    pub support_status: Option<String>,
    pub app_version: String,
    /// `active` atau `revoked`.
    pub status: String,
    pub online: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub last_seen_at: Option<OffsetDateTime>,
    pub applied_publish_no: Option<u32>,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaimRequest {
    #[validate(length(equal = 6, message = "Kode TV terdiri dari 6 angka."))]
    pub code: String,
    pub room_id: Uuid,
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/devices",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [DeviceResponse]), (status = 404)))]
async fn list_devices(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<DeviceResponse>>, ApiError> {
    let devices = repo::list(&state.pool, &scope, tv_service::ONLINE_WINDOW_SECONDS).await?;
    Ok(Json(
        devices
            .into_iter()
            .map(|d| DeviceResponse {
                id: d.id,
                room_id: d.room_id,
                room_number: d.room_number,
                brand: d.brand,
                model: d.model,
                support_status: d.support_status,
                app_version: d.app_version,
                status: d.status,
                online: d.online != 0,
                last_seen_at: d.last_seen_at.map(|t| t.assume_utc()),
                applied_publish_no: d.applied_publish_no,
            })
            .collect(),
    ))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/devices/claim",
    params(("property_id" = Uuid, Path)), request_body = ClaimRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404),
              (status = 409, description = "quota_exceeded atau no_active_subscription"),
              (status = 422)))]
async fn claim_device(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<ClaimRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id = service::claim(&state.pool, &scope, &body.code, body.room_id).await?;
    Ok((StatusCode::CREATED, Json(CreatedResponse { id })))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/devices/{device_id}/revoke",
    params(("property_id" = Uuid, Path), ("device_id" = Uuid, Path)),
    responses((status = 204), (status = 403), (status = 404)))]
async fn revoke_device(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
) -> Result<StatusCode, ApiError> {
    let device_id = path_id(&params, "device_id")?;
    service::revoke(&state.pool, &scope, device_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_devices))
        .routes(routes!(claim_device))
        .routes(routes!(revoke_device))
}
