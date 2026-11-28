use std::collections::HashMap;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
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
    modules::content::{media_repo, media_service, model::MediaRef},
    tenancy::{TenantScope, path_id},
};

/// Alamat relatif yang dipakai CMS (satu origin dengan API).
pub const CMS_MEDIA_BASE: &str = "/media";

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadRequest {
    pub mime: String,
    pub size_bytes: u64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UploadResponse {
    pub media_id: Uuid,
    /// Kirim isi file dengan `PUT` ke alamat ini.
    pub upload_url: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub expires_at: OffsetDateTime,
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/media/uploads",
    params(("property_id" = Uuid, Path)), request_body = UploadRequest,
    responses((status = 201, body = UploadResponse), (status = 403), (status = 404), (status = 422)))]
async fn start_upload(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<UploadRequest>,
) -> Result<(StatusCode, Json<UploadResponse>), ApiError> {
    let ticket =
        media_service::start_upload(&state.pool, &scope, &body.mime, body.size_bytes).await?;
    Ok((
        StatusCode::CREATED,
        Json(UploadResponse {
            media_id: ticket.media_id,
            upload_url: format!("/uploads/{}?token={}", ticket.media_id, ticket.token),
            expires_at: OffsetDateTime::now_utc()
                + time::Duration::seconds(media_service::UPLOAD_TTL_SECONDS.into()),
        }),
    ))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/media/{media_id}/complete",
    params(("property_id" = Uuid, Path), ("media_id" = Uuid, Path)),
    responses((status = 200, body = MediaRef), (status = 403), (status = 404), (status = 422)))]
async fn complete_upload(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
) -> Result<Json<MediaRef>, ApiError> {
    let media_id = path_id(&params, "media_id")?;
    let media =
        media_service::complete(&state.pool, &state.config.media_dir, &scope, media_id).await?;
    Ok(Json(media.with_base(CMS_MEDIA_BASE)))
}

#[derive(Deserialize)]
struct UploadQuery {
    token: String,
}

#[utoipa::path(put, path = "/uploads/{media_id}", tag = "media",
    params(("media_id" = Uuid, Path), ("token" = String, Query)),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses((status = 204), (status = 404), (status = 422)))]
async fn put_upload(
    State(state): State<AppState>,
    Path(params): Path<HashMap<String, String>>,
    Query(query): Query<UploadQuery>,
    bytes: Bytes,
) -> Result<StatusCode, ApiError> {
    let media_id = path_id(&params, "media_id")?;
    media_service::receive_upload(
        &state.pool,
        &state.config.media_dir,
        media_id,
        &query.token,
        &bytes,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Publik seperti CDN: TV mengambil gambar tanpa token.
#[utoipa::path(get, path = "/media/{property_id}/{file_name}", tag = "media",
    params(("property_id" = Uuid, Path), ("file_name" = String, Path)),
    responses((status = 200), (status = 404)))]
async fn get_media(
    State(state): State<AppState>,
    Path((property_id, file_name)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let storage_key = format!("{property_id}/{file_name}");
    // Hanya kunci yang tercatat di database yang dibaca dari disk.
    let mime = media_repo::public_mime(&state.pool, &storage_key)
        .await?
        .ok_or(ApiError::NotFound)?;
    let bytes = tokio::fs::read(media_service::file_path(
        &state.config.media_dir,
        &storage_key,
    ))
    .await
    .map_err(|_| ApiError::NotFound)?;
    let content_type =
        HeaderValue::from_str(&mime).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        ],
        bytes,
    )
        .into_response())
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(start_upload))
        .routes(routes!(complete_upload))
}

/// Route tanpa sesi.
pub fn public_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(put_upload))
        .routes(routes!(get_media))
}
