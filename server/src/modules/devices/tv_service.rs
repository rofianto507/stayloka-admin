use sqlx::MySqlPool;
use time::{Duration, OffsetDateTime, PrimitiveDateTime};
use uuid::Uuid;

use crate::{
    auth::service::{new_token, token_hash},
    error::ApiError,
    modules::devices::{tv_auth::DeviceScope, tv_repo},
};

pub const CODE_TTL: Duration = Duration::minutes(10);
pub const PAIRING_POLL_SECONDS: u32 = 4;
pub const HEARTBEAT_MIN_SECONDS: u32 = 30;
pub const HEARTBEAT_MAX_SECONDS: u32 = 60;
/// Offline jika tidak ada heartbeat selama 3 interval terpanjang.
pub const ONLINE_WINDOW_SECONDS: u32 = 3 * HEARTBEAT_MAX_SECONDS;

fn random_below(limit: u32) -> Result<u32, ApiError> {
    // Buang nilai di ekor rentang agar sebarannya rata.
    let zone = u32::MAX - u32::MAX % limit;
    loop {
        let value = getrandom::u32().map_err(|e| ApiError::Internal(e.to_string()))?;
        if value < zone {
            return Ok(value % limit);
        }
    }
}

/// Jeda acak supaya TV tidak melapor serentak.
pub fn next_poll_seconds() -> Result<u32, ApiError> {
    Ok(HEARTBEAT_MIN_SECONDS + random_below(HEARTBEAT_MAX_SECONDS - HEARTBEAT_MIN_SECONDS + 1)?)
}

pub struct CreatedPairing {
    pub id: Uuid,
    pub code: String,
    pub poll_secret: String,
    pub expires_at: OffsetDateTime,
}

pub struct PairingInput<'a> {
    pub install_id: Uuid,
    pub app_version: &'a str,
    pub hardware: serde_json::Value,
    pub brand: &'a str,
    pub model: &'a str,
}

pub async fn create_pairing(
    pool: &MySqlPool,
    input: PairingInput<'_>,
) -> Result<CreatedPairing, ApiError> {
    tv_repo::expire_waiting(pool).await?;
    let poll_secret = new_token()?;
    let secret_hash = token_hash(&poll_secret);
    // Presisi detik: nilai yang dikirim ke TV sama persis dengan yang disimpan.
    let expires_at = (OffsetDateTime::now_utc() + CODE_TTL)
        .replace_nanosecond(0)
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    for _ in 0..10 {
        let code = format!("{:06}", random_below(1_000_000)?);
        let id = Uuid::now_v7();
        let inserted = tv_repo::insert_pairing(
            pool,
            &tv_repo::NewPairing {
                id,
                code: &code,
                poll_secret_hash: &secret_hash,
                install_id: input.install_id,
                app_version: input.app_version,
                hw_info: input.hardware.clone(),
                hw_brand: input.brand,
                hw_model: input.model,
                expires_at: PrimitiveDateTime::new(expires_at.date(), expires_at.time()),
            },
        )
        .await;
        match inserted {
            Ok(()) => {
                return Ok(CreatedPairing {
                    id,
                    code,
                    poll_secret,
                    expires_at,
                });
            }
            // Kode sedang dipakai pairing lain: coba kode baru.
            Err(e)
                if e.as_database_error()
                    .is_some_and(|d| d.is_unique_violation()) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(ApiError::Internal(
        "tidak menemukan kode pairing kosong".into(),
    ))
}

pub enum PairingState {
    Waiting,
    Claimed {
        device_token: String,
        property_name: String,
        room_number: String,
    },
    Completed,
    Expired,
}

/// Setiap panggilan saat `claimed` membuat token baru dan membatalkan yang lama.
pub async fn poll_pairing(
    pool: &MySqlPool,
    pairing_id: Uuid,
    poll_secret: &str,
) -> Result<PairingState, ApiError> {
    let mut tx = pool.begin().await?;
    let pairing = tv_repo::lock_pairing(&mut tx, pairing_id)
        .await?
        .filter(|p| p.poll_secret_hash == token_hash(poll_secret))
        .ok_or(ApiError::NotFound)?;

    let state = match (pairing.status.as_str(), pairing.lapsed != 0) {
        ("completed", _) => PairingState::Completed,
        ("waiting", false) => PairingState::Waiting,
        ("claimed", false) => {
            let device_id = pairing
                .device_id
                .ok_or_else(|| ApiError::Internal("pairing claimed tanpa device".into()))?;
            let token = new_token()?;
            match tv_repo::replace_token(&mut tx, device_id, &token_hash(&token)).await? {
                Some((property_name, room_number)) => PairingState::Claimed {
                    device_token: token,
                    property_name,
                    room_number,
                },
                None => PairingState::Expired,
            }
        }
        _ => {
            tv_repo::mark_expired(&mut tx, pairing_id).await?;
            PairingState::Expired
        }
    };
    tx.commit().await?;
    Ok(state)
}

/// Panggilan `/config` pertama menandai pairing selesai.
pub async fn complete_pairing(pool: &MySqlPool, scope: &DeviceScope) -> Result<(), ApiError> {
    let Some(pairing_id) = tv_repo::claimed_pairing_id(pool, scope).await? else {
        return Ok(());
    };
    let mut tx = pool.begin().await?;
    // Urutan kunci sama dengan `poll_pairing`: pairing dulu, lalu device.
    if tv_repo::lock_pairing(&mut tx, pairing_id).await?.is_none() {
        return Ok(());
    }
    // Token bisa saja baru diganti oleh polling di antara autentikasi dan titik ini.
    let current = tv_repo::current_token_hash(&mut tx, scope).await?;
    if current.as_deref() != Some(scope.token_hash()) {
        return Err(ApiError::Unauthorized);
    }
    tv_repo::mark_completed(&mut tx, pairing_id).await?;
    tx.commit().await?;
    Ok(())
}

/// Pemetaan sesuai kontrak: trial dianggap aktif, ended dianggap suspended.
pub fn service_state(subscription: Option<&str>) -> &'static str {
    match subscription {
        Some("trial" | "active") => "active",
        Some("past_due") => "past_due",
        _ => "suspended",
    }
}
