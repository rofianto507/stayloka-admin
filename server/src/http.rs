use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequest, Request, State},
    http::{HeaderValue, Method, header},
    middleware::{self, Next},
    response::Response,
};
use serde::de::DeserializeOwned;
use sqlx::MySqlPool;
use tower_cookies::CookieManagerLayer;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use validator::Validate;

use crate::{auth, config::Config, error::ApiError, modules, modules::content::media_service};

#[derive(Clone)]
pub struct AppState {
    pub pool: MySqlPool,
    pub config: Config,
}

/// Body JSON yang sudah divalidasi, dengan format error yang seragam.
pub struct ValidJson<T>(pub T);

impl<T> FromRequest<AppState> for ValidJson<T>
where
    T: DeserializeOwned + Validate,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &AppState) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(req, state)
            .await
            .map_err(|_| ApiError::Validation("Format data yang dikirim belum benar.".into()))?;
        value.validate().map_err(|errors| {
            let message = errors
                .field_errors()
                .values()
                .flat_map(|list| list.iter())
                .filter_map(|e| e.message.as_ref().map(|m| m.to_string()))
                .next()
                .unwrap_or_else(|| "Ada isian yang belum benar.".into());
            ApiError::Validation(message)
        })?;
        Ok(ValidJson(value))
    }
}

/// Perlindungan CSRF: permintaan yang mengubah data wajib berasal dari CMS.
async fn check_origin(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        let origin = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok());
        if origin != Some(state.config.cms_origin.as_str()) {
            return Err(ApiError::ForbiddenOrigin);
        }
    }
    Ok(next.run(req).await)
}

async fn no_store(req: Request, next: Next) -> Response {
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[derive(OpenApi)]
#[openapi(info(title = "Stayloka API", version = "0.1.0"))]
struct ApiDoc;

/// API TV memakai token Bearer, bukan cookie, jadi tanpa pemeriksaan Origin.
fn tv_routes() -> OpenApiRouter<AppState> {
    modules::devices::tv_routes::router()
}

/// Upload (token di URL) dan gambar publik. Tanpa sesi, seperti object storage.
fn media_routes() -> OpenApiRouter<AppState> {
    modules::content::media_routes::public_router()
}

/// Semua route API CMS didaftarkan di sini lewat `OpenApiRouter`, supaya tes
/// isolasi bisa membandingkan daftarnya dengan dokumen OpenAPI.
fn cms_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(auth::routes::router())
        .merge(modules::platform::routes::router())
        .merge(modules::rooms::routes::router())
        .merge(modules::content::routes::router())
        .merge(modules::content::media_routes::router())
        .merge(modules::broadcast::routes::router())
        .merge(modules::devices::routes::router())
        .merge(modules::publish::routes::router())
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    cms_routes()
        .merge(tv_routes())
        .merge(media_routes())
        .split_for_parts()
        .1
}

pub fn app(state: AppState) -> Router {
    let (cms, _) = cms_routes().split_for_parts();
    let cms = cms
        .layer(middleware::from_fn_with_state(state.clone(), check_origin))
        .layer(middleware::from_fn(no_store))
        .layer(CookieManagerLayer::new());
    let (tv, _) = tv_routes().split_for_parts();
    let tv = tv.layer(middleware::from_fn(no_store));

    let (media, _) = media_routes().split_for_parts();
    let media = media.layer(DefaultBodyLimit::max(media_service::MAX_BYTES as usize));

    Router::new()
        .merge(cms)
        .merge(tv)
        .merge(media)
        .route("/healthz", axum::routing::get(|| async { "ok" }))
        .layer(TraceLayer::new_for_http().make_span_with(|request: &Request| {
            tracing::debug_span!("request", method = %request.method(), path = request.uri().path())
        }))
        .with_state(state)
}
