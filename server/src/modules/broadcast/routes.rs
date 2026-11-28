use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;
use validator::Validate;

use crate::{
    error::ApiError,
    http::{AppState, ValidJson},
    modules::{
        broadcast::{
            model::{ChannelCategory, Protocol, SourceMode},
            repo::{self, Target},
            service,
        },
        content::{media_repo, media_routes::CMS_MEDIA_BASE, model::MediaRef},
        platform::routes::CreatedResponse,
    },
    tenancy::{Role, TenantScope, path_id},
};

type Params = Path<HashMap<String, String>>;

fn created(id: Uuid) -> (StatusCode, Json<CreatedResponse>) {
    (StatusCode::CREATED, Json(CreatedResponse { id }))
}

// --- Kategori ----------------------------------------------------------------

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRequest {
    pub name: String,
    #[validate(range(min = 0, max = 9999, message = "Urutan harus 0 sampai 9999."))]
    pub sort_order: i32,
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/channel-categories",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [ChannelCategory]), (status = 403), (status = 404)))]
async fn list_categories(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<ChannelCategory>>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let list = repo::list_categories(&mut conn, &scope).await?;
    Ok(Json(
        list.into_iter()
            .map(|c| ChannelCategory {
                id: c.id,
                name: c.name,
                sort_order: c.sort_order,
            })
            .collect(),
    ))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/channel-categories",
    params(("property_id" = Uuid, Path)), request_body = CategoryRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404), (status = 422)))]
async fn create_category(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<CategoryRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id = service::create_category(&state.pool, &scope, &body.name, body.sort_order).await?;
    Ok(created(id))
}

#[utoipa::path(put, path = "/api/v1/properties/{property_id}/channel-categories/{category_id}",
    params(("property_id" = Uuid, Path), ("category_id" = Uuid, Path)),
    request_body = CategoryRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 422)))]
async fn update_category(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Params,
    ValidJson(body): ValidJson<CategoryRequest>,
) -> Result<StatusCode, ApiError> {
    let id = path_id(&params, "category_id")?;
    service::update_category(&state.pool, &scope, id, &body.name, body.sort_order).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/properties/{property_id}/channel-categories/{category_id}",
    params(("property_id" = Uuid, Path), ("category_id" = Uuid, Path)),
    responses((status = 204), (status = 403), (status = 404), (status = 409)))]
async fn delete_category(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Params,
) -> Result<StatusCode, ApiError> {
    let id = path_id(&params, "category_id")?;
    service::delete_category(&state.pool, &scope, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Kanal -------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChannelResponse {
    pub id: Uuid,
    pub category_id: Option<Uuid>,
    pub number: u32,
    pub name: String,
    pub logo: Option<MediaRef>,
    pub stream_url: String,
    pub protocol: Protocol,
    pub enabled: bool,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChannelRequest {
    pub category_id: Option<Uuid>,
    #[validate(range(min = 1, max = 9999, message = "Nomor kanal harus 1 sampai 9999."))]
    pub number: u32,
    pub name: String,
    pub logo_media_id: Option<Uuid>,
    pub stream_url: String,
    pub protocol: Protocol,
    pub enabled: bool,
}

impl From<ChannelRequest> for service::ChannelDraft {
    fn from(r: ChannelRequest) -> Self {
        Self {
            category_id: r.category_id,
            number: r.number,
            name: r.name,
            logo_media_id: r.logo_media_id,
            stream_url: r.stream_url,
            protocol: r.protocol,
            enabled: r.enabled,
        }
    }
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/channels",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [ChannelResponse]), (status = 403), (status = 404)))]
async fn list_channels(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<ChannelResponse>>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let media = media_repo::ready_by_id(&mut conn, &scope).await?;
    let channels = repo::list_channels(&mut conn, &scope)
        .await?
        .into_iter()
        .map(|c| {
            Ok(ChannelResponse {
                id: c.id,
                category_id: c.category_id,
                number: c.number,
                name: c.name,
                logo: c
                    .logo_media_id
                    .and_then(|id| media.get(&id).cloned())
                    .map(|m| m.with_base(CMS_MEDIA_BASE)),
                stream_url: c.stream_url,
                protocol: Protocol::parse(&c.protocol)?,
                enabled: c.enabled,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(channels))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/channels",
    params(("property_id" = Uuid, Path)), request_body = ChannelRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404),
              (status = 409), (status = 422)))]
async fn create_channel(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<ChannelRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id = service::save_channel(&state.pool, &scope, None, body.into()).await?;
    Ok(created(id))
}

#[utoipa::path(put, path = "/api/v1/properties/{property_id}/channels/{channel_id}",
    params(("property_id" = Uuid, Path), ("channel_id" = Uuid, Path)),
    request_body = ChannelRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 409), (status = 422)))]
async fn update_channel(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Params,
    ValidJson(body): ValidJson<ChannelRequest>,
) -> Result<StatusCode, ApiError> {
    let id = path_id(&params, "channel_id")?;
    service::save_channel(&state.pool, &scope, Some(id), body.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/properties/{property_id}/channels/{channel_id}",
    params(("property_id" = Uuid, Path), ("channel_id" = Uuid, Path)),
    responses((status = 204), (status = 403), (status = 404)))]
async fn delete_channel(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Params,
) -> Result<StatusCode, ApiError> {
    let id = path_id(&params, "channel_id")?;
    service::delete_channel(&state.pool, &scope, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportRequest {
    /// Isi file M3U yang dipilih pengguna. Server tidak mengambil dari alamat web.
    pub content: String,
}

#[derive(Serialize, ToSchema)]
pub struct SkippedLine {
    pub line: usize,
    pub reason: String,
}

#[derive(Serialize, ToSchema)]
pub struct ImportResponse {
    pub imported: u32,
    pub skipped: Vec<SkippedLine>,
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/channels/import",
    params(("property_id" = Uuid, Path)), request_body = ImportRequest,
    responses((status = 200, body = ImportResponse), (status = 403), (status = 404), (status = 422)))]
async fn import_channels(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<ImportRequest>,
) -> Result<Json<ImportResponse>, ApiError> {
    let result = service::import_m3u(&state.pool, &scope, &body.content).await?;
    Ok(Json(ImportResponse {
        imported: result.imported,
        skipped: result
            .skipped
            .into_iter()
            .map(|s| SkippedLine {
                line: s.line,
                reason: s.reason.to_owned(),
            })
            .collect(),
    }))
}

// --- Sumber TV ---------------------------------------------------------------

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceResponse {
    pub id: Uuid,
    pub mode: SourceMode,
    pub label: String,
    #[schema(value_type = serde_json::Value)]
    pub config: Value,
    pub enabled: bool,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceRequest {
    pub mode: SourceMode,
    pub label: String,
    #[schema(value_type = serde_json::Value)]
    pub config: Value,
    pub enabled: bool,
}

impl From<SourceRequest> for service::SourceDraft {
    fn from(r: SourceRequest) -> Self {
        Self {
            mode: r.mode,
            label: r.label,
            config: r.config,
            enabled: r.enabled,
        }
    }
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/tv-sources",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [SourceResponse]), (status = 403), (status = 404)))]
async fn list_sources(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<SourceResponse>>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let sources = repo::list_sources(&mut conn, &scope)
        .await?
        .into_iter()
        .map(|s| {
            Ok(SourceResponse {
                id: s.id,
                mode: SourceMode::parse(&s.mode)?,
                label: s.label,
                config: s.config.0,
                enabled: s.enabled,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(sources))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/tv-sources",
    params(("property_id" = Uuid, Path)), request_body = SourceRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404), (status = 422)))]
async fn create_source(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<SourceRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id = service::save_source(&state.pool, &scope, None, body.into()).await?;
    Ok(created(id))
}

#[utoipa::path(put, path = "/api/v1/properties/{property_id}/tv-sources/{source_id}",
    params(("property_id" = Uuid, Path), ("source_id" = Uuid, Path)),
    request_body = SourceRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 422)))]
async fn update_source(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Params,
    ValidJson(body): ValidJson<SourceRequest>,
) -> Result<StatusCode, ApiError> {
    let id = path_id(&params, "source_id")?;
    service::save_source(&state.pool, &scope, Some(id), body.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/properties/{property_id}/tv-sources/{source_id}",
    params(("property_id" = Uuid, Path), ("source_id" = Uuid, Path)),
    responses((status = 204), (status = 403), (status = 404), (status = 409)))]
async fn delete_source(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Params,
) -> Result<StatusCode, ApiError> {
    let id = path_id(&params, "source_id")?;
    service::delete_source(&state.pool, &scope, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Penugasan ---------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AssignmentScope {
    Property,
    Profile,
    Room,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentResponse {
    pub scope: AssignmentScope,
    pub device_profile_id: Option<Uuid>,
    pub room_id: Option<Uuid>,
    /// Sesuai urutan tampil.
    pub tv_source_ids: Vec<Uuid>,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentRequest {
    pub scope: AssignmentScope,
    pub device_profile_id: Option<Uuid>,
    pub room_id: Option<Uuid>,
    /// Daftar kosong menghapus penugasan sasaran ini.
    pub tv_source_ids: Vec<Uuid>,
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/tv-source-assignments",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [AssignmentResponse]), (status = 403), (status = 404)))]
async fn list_assignments(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<AssignmentResponse>>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let mut result: Vec<AssignmentResponse> = Vec::new();
    // Baris sudah terurut per sasaran.
    for row in repo::list_assignments(&mut conn, &scope).await? {
        let kind = match row.scope.as_str() {
            "property" => AssignmentScope::Property,
            "profile" => AssignmentScope::Profile,
            _ => AssignmentScope::Room,
        };
        match result.last_mut() {
            Some(last)
                if last.room_id == row.room_id
                    && last.device_profile_id == row.device_profile_id =>
            {
                last.tv_source_ids.push(row.tv_source_id)
            }
            _ => result.push(AssignmentResponse {
                scope: kind,
                device_profile_id: row.device_profile_id,
                room_id: row.room_id,
                tv_source_ids: vec![row.tv_source_id],
            }),
        }
    }
    Ok(Json(result))
}

#[utoipa::path(put, path = "/api/v1/properties/{property_id}/tv-source-assignments",
    params(("property_id" = Uuid, Path)), request_body = AssignmentRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 422)))]
async fn put_assignments(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<AssignmentRequest>,
) -> Result<StatusCode, ApiError> {
    let target = match (body.scope, body.device_profile_id, body.room_id) {
        (AssignmentScope::Property, None, None) => Target::Property,
        (AssignmentScope::Profile, Some(profile), None) => Target::Profile(profile),
        (AssignmentScope::Room, None, Some(room)) => Target::Room(room),
        _ => {
            return Err(ApiError::Validation(
                "Sasaran penugasan tidak sesuai dengan cakupannya.".into(),
            ));
        }
    };
    service::assign(&state.pool, &scope, target, &body.tv_source_ids).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProfileResponse {
    pub id: Uuid,
    pub brand: String,
    pub model: String,
    pub support_status: String,
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/device-profiles",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [ProfileResponse]), (status = 403), (status = 404)))]
async fn list_profiles(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<ProfileResponse>>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let list = repo::property_profiles(&mut conn, &scope).await?;
    Ok(Json(
        list.into_iter()
            .map(|p| ProfileResponse {
                id: p.id,
                brand: p.brand,
                model: p.model,
                support_status: p.support_status,
            })
            .collect(),
    ))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_categories, create_category))
        .routes(routes!(update_category, delete_category))
        .routes(routes!(list_channels, create_channel))
        .routes(routes!(import_channels))
        .routes(routes!(update_channel, delete_channel))
        .routes(routes!(list_sources, create_source))
        .routes(routes!(update_source, delete_source))
        .routes(routes!(list_assignments, put_assignments))
        .routes(routes!(list_profiles))
}
