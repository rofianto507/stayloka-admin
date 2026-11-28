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
    error::ApiError,
    http::{AppState, ValidJson},
    modules::{
        platform::routes::CreatedResponse,
        rooms::{repo, service},
    },
    tenancy::{TenantScope, path_id},
};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomResponse {
    pub id: Uuid,
    pub number: String,
    pub name: String,
    pub device_count: i64,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomRequest {
    #[validate(length(min = 1, max = 20, message = "Nomor kamar harus 1 sampai 20 karakter."))]
    pub number: String,
    #[validate(length(
        min = 1,
        max = 120,
        message = "Nama kamar harus 1 sampai 120 karakter."
    ))]
    pub name: String,
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/rooms",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [RoomResponse]), (status = 404)))]
async fn list_rooms(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<RoomResponse>>, ApiError> {
    let rooms = repo::list(&state.pool, &scope).await?;
    Ok(Json(
        rooms
            .into_iter()
            .map(|r| RoomResponse {
                id: r.id,
                number: r.number,
                name: r.name,
                device_count: r.device_count,
            })
            .collect(),
    ))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/rooms",
    params(("property_id" = Uuid, Path)), request_body = RoomRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404),
              (status = 409), (status = 422)))]
async fn create_room(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<RoomRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id = service::create(&state.pool, &scope, &body.number, &body.name).await?;
    Ok((StatusCode::CREATED, Json(CreatedResponse { id })))
}

#[utoipa::path(patch, path = "/api/v1/properties/{property_id}/rooms/{room_id}",
    params(("property_id" = Uuid, Path), ("room_id" = Uuid, Path)), request_body = RoomRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 409), (status = 422)))]
async fn update_room(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
    ValidJson(body): ValidJson<RoomRequest>,
) -> Result<StatusCode, ApiError> {
    let room_id = path_id(&params, "room_id")?;
    service::update(&state.pool, &scope, room_id, &body.number, &body.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_rooms, create_room))
        .routes(routes!(update_room))
}
