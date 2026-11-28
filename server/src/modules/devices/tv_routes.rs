//! Kontrak TV v0 (`/tv/v1`). Lihat bagian "Kontrak TV v0" di context-admin.md.

use std::collections::{BTreeMap, HashMap};

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;
use validator::Validate;

use crate::{
    error::ApiError,
    http::{AppState, ValidJson},
    modules::{
        broadcast::model::TvSource,
        devices::{
            tv_auth::DeviceScope,
            tv_repo,
            tv_service::{self, PairingState},
        },
        publish::snapshot::Snapshot,
    },
    tenancy::path_id,
};

const POLL_SECRET_HEADER: &str = "x-poll-secret";
const MAX_ITEMS: usize = 50;

#[derive(Deserialize, Serialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    #[validate(length(min = 1, max = 80))]
    pub brand: String,
    #[validate(length(min = 1, max = 80))]
    pub model: String,
    #[validate(length(max = 32))]
    pub android_version: String,
    pub sdk_int: u32,
    pub is_android_tv: bool,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairingRequest {
    pub install_id: Uuid,
    #[validate(length(min = 1, max = 32))]
    pub app_version: String,
    #[validate(nested)]
    pub hardware: Hardware,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairingCreated {
    pub pairing_id: Uuid,
    pub code: String,
    pub poll_secret: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub expires_at: OffsetDateTime,
    pub poll_interval_sec: u32,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairingStatus {
    /// `waiting`, `claimed`, `completed`, atau `expired`.
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_number: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub publish_no: u32,
    pub property_rev: u64,
    pub room_rev: u64,
}

#[derive(Deserialize, Serialize, ToSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum CommandOutcome {
    Done,
    Failed,
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub id: Uuid,
    pub status: CommandOutcome,
    pub detail: Option<String>,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HeartbeatRequest {
    #[validate(length(min = 1, max = 32))]
    pub app_version: String,
    pub applied: Applied,
    #[serde(default)]
    #[validate(length(max = 50))]
    pub command_results: Vec<CommandResult>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HeartbeatResponse {
    pub publish_no: u32,
    pub property_rev: u64,
    pub room_rev: u64,
    /// `active`, `past_due`, atau `suspended`.
    pub service: &'static str,
    pub next_poll_sec: u32,
    pub commands: Vec<Command>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfigResponse {
    pub publish_no: u32,
    #[serde(flatten)]
    pub snapshot: Snapshot,
    #[schema(value_type = Option<Object>)]
    pub technician_pin: Option<Value>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiveRoom {
    pub number: String,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiveStay {
    pub guest_name: Option<String>,
    pub language: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiveResponse {
    pub property_rev: u64,
    pub room_rev: u64,
    pub room: LiveRoom,
    pub stay: Option<LiveStay>,
    #[schema(value_type = Vec<Object>)]
    pub announcements: Vec<Value>,
    /// null = pakai `config.tvSources`; jika berisi, mengganti seluruhnya.
    pub room_tv_sources: Option<Vec<TvSource>>,
}

#[derive(Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapabilitiesRequest {
    pub capabilities: BTreeMap<String, bool>,
}

#[utoipa::path(post, path = "/tv/v1/pairings", tag = "tv", request_body = PairingRequest,
    responses((status = 201, body = PairingCreated), (status = 422)))]
async fn create_pairing(
    State(state): State<AppState>,
    ValidJson(body): ValidJson<PairingRequest>,
) -> Result<(StatusCode, Json<PairingCreated>), ApiError> {
    let hardware =
        serde_json::to_value(&body.hardware).map_err(|e| ApiError::Internal(e.to_string()))?;
    let created = tv_service::create_pairing(
        &state.pool,
        tv_service::PairingInput {
            install_id: body.install_id,
            app_version: &body.app_version,
            hardware,
            brand: &body.hardware.brand,
            model: &body.hardware.model,
        },
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(PairingCreated {
            pairing_id: created.id,
            code: created.code,
            poll_secret: created.poll_secret,
            expires_at: created.expires_at,
            poll_interval_sec: tv_service::PAIRING_POLL_SECONDS,
        }),
    ))
}

#[utoipa::path(get, path = "/tv/v1/pairings/{pairing_id}", tag = "tv",
    params(("pairing_id" = Uuid, Path), ("X-Poll-Secret" = String, Header)),
    responses((status = 200, body = PairingStatus), (status = 404)))]
async fn get_pairing(
    State(state): State<AppState>,
    Path(params): Path<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<PairingStatus>, ApiError> {
    let pairing_id = path_id(&params, "pairing_id")?;
    let secret = headers
        .get(POLL_SECRET_HEADER)
        .and_then(|v| v.to_str().ok())
        .ok_or(ApiError::NotFound)?;
    let mut response = PairingStatus {
        status: "waiting",
        device_token: None,
        property_name: None,
        room_number: None,
    };
    match tv_service::poll_pairing(&state.pool, pairing_id, secret).await? {
        PairingState::Waiting => {}
        PairingState::Completed => response.status = "completed",
        PairingState::Expired => response.status = "expired",
        PairingState::Claimed {
            device_token,
            property_name,
            room_number,
        } => {
            response = PairingStatus {
                status: "claimed",
                device_token: Some(device_token),
                property_name: Some(property_name),
                room_number: Some(room_number),
            };
        }
    }
    Ok(Json(response))
}

#[utoipa::path(post, path = "/tv/v1/heartbeat", tag = "tv", request_body = HeartbeatRequest,
    responses((status = 200, body = HeartbeatResponse), (status = 401), (status = 422)))]
async fn heartbeat(
    State(state): State<AppState>,
    scope: DeviceScope,
    ValidJson(body): ValidJson<HeartbeatRequest>,
) -> Result<Json<HeartbeatResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    tv_repo::record_heartbeat(
        &mut tx,
        &scope,
        &body.app_version,
        body.applied.publish_no,
        body.applied.property_rev,
        body.applied.room_rev,
    )
    .await?;
    for result in &body.command_results {
        let status = match result.status {
            CommandOutcome::Done => "done",
            CommandOutcome::Failed => "failed",
        };
        let detail = result
            .detail
            .as_ref()
            .map(|d| d.chars().take(500).collect::<String>());
        tv_repo::finish_command(&mut tx, &scope, result.id, status, detail.as_deref()).await?;
    }
    let commands = tv_repo::deliver_commands(&mut tx, &scope).await?;
    let revisions = tv_repo::revisions(&mut tx, &scope).await?;
    let subscription = tv_repo::subscription_status(&mut tx, &scope).await?;
    tx.commit().await?;

    Ok(Json(HeartbeatResponse {
        publish_no: revisions.publish_no,
        property_rev: revisions.property_rev,
        room_rev: revisions.room_rev,
        service: tv_service::service_state(subscription.as_deref()),
        next_poll_sec: tv_service::next_poll_seconds()?,
        commands: commands
            .into_iter()
            .map(|(id, kind)| Command { id, kind })
            .collect(),
    }))
}

/// Versi publish yang sedang berlaku beserta nomornya.
async fn published(
    state: &AppState,
    scope: &DeviceScope,
) -> Result<Option<(u32, Snapshot)>, ApiError> {
    tv_repo::published_snapshot(&state.pool, scope)
        .await?
        .map(|(no, value)| {
            serde_json::from_value(value)
                .map(|snapshot| (no, snapshot))
                .map_err(|e| ApiError::Internal(format!("snapshot rusak: {e}")))
        })
        .transpose()
}

#[utoipa::path(get, path = "/tv/v1/config", tag = "tv",
    responses((status = 200, body = ConfigResponse), (status = 304), (status = 401)))]
async fn config(
    State(state): State<AppState>,
    scope: DeviceScope,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (publish_no, snapshot) = match published(&state, &scope).await? {
        Some(found) => found,
        None => (
            0,
            Snapshot::empty(tv_repo::unpublished_property(&state.pool, &scope).await?),
        ),
    };
    let profile = tv_repo::device_profile(&state.pool, &scope).await?;
    let mut snapshot = snapshot.for_device(profile);
    snapshot.set_media_base(&state.config.media_base_url);
    let body = serde_json::to_vec(&ConfigResponse {
        publish_no,
        snapshot,
        technician_pin: None,
    })
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    let digest: String = Sha256::digest(&body)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let etag = format!("\"{digest}\"");

    tv_service::complete_pairing(&state.pool, &scope).await?;

    let unchanged = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|candidate| candidate.trim() == etag));
    let etag_value = HeaderValue::from_str(&etag).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(if unchanged {
        (StatusCode::NOT_MODIFIED, [(header::ETAG, etag_value)]).into_response()
    } else {
        (
            [
                (header::ETAG, etag_value),
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                ),
            ],
            body,
        )
            .into_response()
    })
}

#[utoipa::path(get, path = "/tv/v1/live", tag = "tv",
    responses((status = 200, body = LiveResponse), (status = 401)))]
async fn live(
    State(state): State<AppState>,
    scope: DeviceScope,
) -> Result<Json<LiveResponse>, ApiError> {
    // Revisi dibaca lebih dulu: jika data berubah sesudahnya, TV akan mengambil lagi.
    let mut conn = state.pool.acquire().await?;
    let revisions = tv_repo::revisions(&mut conn, &scope).await?;
    drop(conn);
    let (number, name) = tv_repo::room(&state.pool, &scope).await?;
    let stay = tv_repo::active_stay(&state.pool, &scope).await?;
    let room_source_ids = tv_repo::room_source_ids(&state.pool, &scope).await?;
    let room_tv_sources = if room_source_ids.is_empty() {
        None
    } else {
        published(&state, &scope)
            .await?
            .map(|(_, snapshot)| snapshot.resolve_sources(&room_source_ids))
            // Tidak ada yang bisa dipakai: TV kembali ke daftar dari /config.
            .filter(|list| !list.is_empty())
    };
    Ok(Json(LiveResponse {
        property_rev: revisions.property_rev,
        room_rev: revisions.room_rev,
        room: LiveRoom { number, name },
        stay: stay.map(|(guest_name, language)| LiveStay {
            guest_name,
            language,
        }),
        announcements: Vec::new(),
        room_tv_sources,
    }))
}

#[utoipa::path(put, path = "/tv/v1/capabilities", tag = "tv", request_body = CapabilitiesRequest,
    responses((status = 204), (status = 401), (status = 422)))]
async fn put_capabilities(
    State(state): State<AppState>,
    scope: DeviceScope,
    ValidJson(body): ValidJson<CapabilitiesRequest>,
) -> Result<StatusCode, ApiError> {
    let valid_name = |name: &String| !name.is_empty() && name.len() <= 64 && name.is_ascii();
    if body.capabilities.len() > MAX_ITEMS || !body.capabilities.keys().all(valid_name) {
        return Err(ApiError::Validation(
            "Daftar capabilities tidak valid.".into(),
        ));
    }
    let list: Vec<(&str, bool)> = body
        .capabilities
        .iter()
        .map(|(name, value)| (name.as_str(), *value))
        .collect();
    let mut tx = state.pool.begin().await?;
    tv_repo::replace_capabilities(&mut tx, &scope, &list).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_pairing))
        .routes(routes!(get_pairing))
        .routes(routes!(heartbeat))
        .routes(routes!(config))
        .routes(routes!(live))
        .routes(routes!(put_capabilities))
}
