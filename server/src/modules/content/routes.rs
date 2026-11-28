use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;
use validator::Validate;

use crate::{
    error::ApiError,
    http::{AppState, ValidJson},
    modules::{
        content::{
            media_repo,
            media_routes::CMS_MEDIA_BASE,
            model::{ContentType, LayoutTemplate, LocalizedText, MediaRef, MenuType, ThemeColors},
            repo, service,
        },
        platform::routes::CreatedResponse,
    },
    tenancy::{Role, TenantScope, path_id},
};

fn stored<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, ApiError> {
    serde_json::from_value(value).map_err(|e| ApiError::Internal(format!("data rusak: {e}")))
}

// --- Tema --------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThemeResponse {
    pub layout_template: LayoutTemplate,
    pub colors: ThemeColors,
    pub logo: Option<MediaRef>,
    pub background: Option<MediaRef>,
}

#[derive(Serialize, ToSchema)]
pub struct ThemeEnvelope {
    /// null jika tema belum pernah disimpan.
    pub theme: Option<ThemeResponse>,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThemeRequest {
    pub layout_template: LayoutTemplate,
    pub colors: ThemeColors,
    pub logo_media_id: Option<Uuid>,
    pub background_media_id: Option<Uuid>,
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/theme",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = ThemeEnvelope), (status = 403), (status = 404)))]
async fn get_theme(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<ThemeEnvelope>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let media = media_repo::ready_by_id(&mut conn, &scope).await?;
    let find = |id: Option<Uuid>| {
        id.and_then(|id| media.get(&id).cloned())
            .map(|m| m.with_base(CMS_MEDIA_BASE))
    };
    let theme = match repo::find_theme(&mut conn, &scope).await? {
        Some(t) => Some(ThemeResponse {
            layout_template: LayoutTemplate::parse(&t.layout_template)?,
            logo: find(t.logo_media_id),
            background: find(t.bg_media_id),
            colors: stored(t.colors.0)?,
        }),
        None => None,
    };
    Ok(Json(ThemeEnvelope { theme }))
}

#[utoipa::path(put, path = "/api/v1/properties/{property_id}/theme",
    params(("property_id" = Uuid, Path)), request_body = ThemeRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 422)))]
async fn put_theme(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<ThemeRequest>,
) -> Result<StatusCode, ApiError> {
    service::save_theme(
        &state.pool,
        &scope,
        service::ThemeDraft {
            layout_template: body.layout_template,
            colors: body.colors,
            logo_media_id: body.logo_media_id,
            background_media_id: body.background_media_id,
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Menu --------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MenuResponse {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub kind: MenuType,
    pub label: LocalizedText,
    pub sort_order: i32,
    pub enabled: bool,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MenuRequest {
    #[serde(rename = "type")]
    pub kind: MenuType,
    pub label: LocalizedText,
    #[validate(range(min = 0, max = 9999, message = "Urutan harus 0 sampai 9999."))]
    pub sort_order: i32,
    pub enabled: bool,
}

impl From<MenuRequest> for service::MenuDraft {
    fn from(r: MenuRequest) -> Self {
        Self {
            kind: r.kind,
            label: r.label,
            sort_order: r.sort_order,
            enabled: r.enabled,
        }
    }
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/menus",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [MenuResponse]), (status = 403), (status = 404)))]
async fn list_menus(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<MenuResponse>>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let menus = repo::list_menus(&mut conn, &scope)
        .await?
        .into_iter()
        .map(|m| {
            Ok(MenuResponse {
                id: m.id,
                kind: MenuType::parse(&m.kind)?,
                label: stored(m.label.0)?,
                sort_order: m.sort_order,
                enabled: m.enabled,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(menus))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/menus",
    params(("property_id" = Uuid, Path)), request_body = MenuRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404), (status = 422)))]
async fn create_menu(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<MenuRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id = service::create_menu(&state.pool, &scope, body.into()).await?;
    Ok((StatusCode::CREATED, Json(CreatedResponse { id })))
}

#[utoipa::path(put, path = "/api/v1/properties/{property_id}/menus/{menu_id}",
    params(("property_id" = Uuid, Path), ("menu_id" = Uuid, Path)), request_body = MenuRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 422)))]
async fn update_menu(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
    ValidJson(body): ValidJson<MenuRequest>,
) -> Result<StatusCode, ApiError> {
    let menu_id = path_id(&params, "menu_id")?;
    service::update_menu(&state.pool, &scope, menu_id, body.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/properties/{property_id}/menus/{menu_id}",
    params(("property_id" = Uuid, Path), ("menu_id" = Uuid, Path)),
    responses((status = 204), (status = 403), (status = 404), (status = 409)))]
async fn delete_menu(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
) -> Result<StatusCode, ApiError> {
    let menu_id = path_id(&params, "menu_id")?;
    service::delete_menu(&state.pool, &scope, menu_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Konten ------------------------------------------------------------------

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContentResponse {
    pub id: Uuid,
    pub menu_id: Option<Uuid>,
    #[serde(rename = "type")]
    pub kind: ContentType,
    pub title: LocalizedText,
    #[schema(value_type = Object)]
    pub body: Value,
    pub media: Option<MediaRef>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub starts_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub ends_at: Option<OffsetDateTime>,
    pub sort_order: i32,
    pub enabled: bool,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContentRequest {
    pub menu_id: Option<Uuid>,
    #[serde(rename = "type")]
    pub kind: ContentType,
    pub title: LocalizedText,
    /// wifi `{ssid,password}`, app_shortcut `{packageName}`, contact `{phone}`,
    /// lainnya `{text:{id,en}}`.
    #[schema(value_type = serde_json::Value)]
    pub body: Value,
    pub media_id: Option<Uuid>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub starts_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub ends_at: Option<OffsetDateTime>,
    #[validate(range(min = 0, max = 9999, message = "Urutan harus 0 sampai 9999."))]
    pub sort_order: i32,
    pub enabled: bool,
}

impl From<ContentRequest> for service::ContentDraft {
    fn from(r: ContentRequest) -> Self {
        Self {
            menu_id: r.menu_id,
            kind: r.kind,
            title: r.title,
            body: r.body,
            media_id: r.media_id,
            starts_at: r.starts_at,
            ends_at: r.ends_at,
            sort_order: r.sort_order,
            enabled: r.enabled,
        }
    }
}

#[utoipa::path(get, path = "/api/v1/properties/{property_id}/contents",
    params(("property_id" = Uuid, Path)),
    responses((status = 200, body = [ContentResponse]), (status = 403), (status = 404)))]
async fn list_contents(
    State(state): State<AppState>,
    scope: TenantScope,
) -> Result<Json<Vec<ContentResponse>>, ApiError> {
    scope.require(Role::Admin)?;
    let mut conn = state.pool.acquire().await?;
    let media = media_repo::ready_by_id(&mut conn, &scope).await?;
    let contents = repo::list_contents(&mut conn, &scope)
        .await?
        .into_iter()
        .map(|c| {
            Ok(ContentResponse {
                id: c.id,
                menu_id: c.menu_id,
                kind: ContentType::parse(&c.kind)?,
                title: stored(c.title.0)?,
                body: c.body.0,
                media: c
                    .media_id
                    .and_then(|id| media.get(&id).cloned())
                    .map(|m| m.with_base(CMS_MEDIA_BASE)),
                starts_at: c.starts_at.map(|t| t.assume_utc()),
                ends_at: c.ends_at.map(|t| t.assume_utc()),
                sort_order: c.sort_order,
                enabled: c.enabled,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(contents))
}

#[utoipa::path(post, path = "/api/v1/properties/{property_id}/contents",
    params(("property_id" = Uuid, Path)), request_body = ContentRequest,
    responses((status = 201, body = CreatedResponse), (status = 403), (status = 404), (status = 422)))]
async fn create_content(
    State(state): State<AppState>,
    scope: TenantScope,
    ValidJson(body): ValidJson<ContentRequest>,
) -> Result<(StatusCode, Json<CreatedResponse>), ApiError> {
    let id = service::create_content(&state.pool, &scope, body.into()).await?;
    Ok((StatusCode::CREATED, Json(CreatedResponse { id })))
}

#[utoipa::path(put, path = "/api/v1/properties/{property_id}/contents/{content_id}",
    params(("property_id" = Uuid, Path), ("content_id" = Uuid, Path)),
    request_body = ContentRequest,
    responses((status = 204), (status = 403), (status = 404), (status = 422)))]
async fn update_content(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
    ValidJson(body): ValidJson<ContentRequest>,
) -> Result<StatusCode, ApiError> {
    let content_id = path_id(&params, "content_id")?;
    service::update_content(&state.pool, &scope, content_id, body.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/properties/{property_id}/contents/{content_id}",
    params(("property_id" = Uuid, Path), ("content_id" = Uuid, Path)),
    responses((status = 204), (status = 403), (status = 404)))]
async fn delete_content(
    State(state): State<AppState>,
    scope: TenantScope,
    Path(params): Path<HashMap<String, String>>,
) -> Result<StatusCode, ApiError> {
    let content_id = path_id(&params, "content_id")?;
    service::delete_content(&state.pool, &scope, content_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_theme, put_theme))
        .routes(routes!(list_menus, create_menu))
        .routes(routes!(update_menu, delete_menu))
        .routes(routes!(list_contents, create_content))
        .routes(routes!(update_content, delete_content))
}
