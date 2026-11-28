use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    error::ApiError,
    http::AppState,
    modules::publish::{repo, service},
    tenancy::{Role, TenantScope},
};

const HISTORY_LIMIT: u32 = 20;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PublishResponse {
    pub version_no: u32,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VersionResponse {
    pub version_no: u32,
    pub published_by: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PublishStatusResponse {
    /// 0 jika belum pernah publish.
    pub current_publish_no: u32,
    pub has_unpublished_changes: bool,
    pub versions: Vec<VersionResponse>,
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/publish",
    params(("property_id" = Uuid, Path)),
    responses((status = 201, body = PublishResponse), (status = 403), (status = 404)))]
async fn publish(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<(StatusCode, Json<PublishResponse>), ApiError> {
    let version_no = service::publish(&state.pool, &scope).await?;
    Ok((StatusCode::CREATED, Json(PublishResponse { version_no })))
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/publish-versions",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = PublishStatusResponse), (status = 403), (status = 404)))]
async fn list_versions(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<PublishStatusResponse>, ApiError> {
    scope.require(Role::Admin)?;
    let versions = repo::list_versions(&state.pool, &scope, HISTORY_LIMIT).await?;
    let mut conn = state.pool.acquire().await?;
    let property = repo::draft_property(&mut conn, &scope)
        .await?
        .ok_or(ApiError::NotFound)?;
    let draft_checksum = service::build_draft(&mut conn, &scope, property)
        .await?
        .checksum()?;
    let latest = versions.first();
    Ok(Json(PublishStatusResponse {
        current_publish_no: latest.map_or(0, |v| v.version_no),
        has_unpublished_changes: latest.is_none_or(|v| v.checksum != draft_checksum),
        versions: versions
            .into_iter()
            .map(|v| VersionResponse {
                version_no: v.version_no,
                published_by: v.published_by_email,
                published_at: v.published_at.assume_utc(),
            })
            .collect(),
    }))
}

#[utoipa::path(post,
    path = "/api/v1/properties/{property_id}/publish-versions/{version_no}/republish",
    params(("property_id" = Uuid, Path), ("version_no" = u32, Path)),
    responses((status = 201, body = PublishResponse), (status = 403), (status = 404)))]
async fn republish(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
) -> Result<(StatusCode, Json<PublishResponse>), ApiError> {
    let source = params
        .get("version_no")
        .and_then(|v| v.parse().ok())
        .ok_or(ApiError::NotFound)?;
    let version_no = service::republish(&state.pool, &scope, source).await?;
    Ok((StatusCode::CREATED, Json(PublishResponse { version_no })))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(publish))
        .routes(routes!(list_versions))
        .routes(routes!(republish))
}
