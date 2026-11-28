//! Sisi TV. Data properti memakai DeviceScope; pairing memakai id + poll secret.

use serde_json::Value;
use sqlx::{MySqlConnection, MySqlPool, types::Json};
use time::PrimitiveDateTime;
use uuid::Uuid;

use crate::modules::{devices::tv_auth::DeviceScope, publish::snapshot::SnapshotProperty};

// --- Pairing -----------------------------------------------------------------

/// Membebaskan kode yang sudah lewat waktu agar bisa dipakai lagi.
///
/// Diubah satu per satu lewat primary key, supaya urutan kuncinya sama dengan
/// `mark_expired`. UPDATE massal lewat indeks `expires_at` bisa deadlock.
pub async fn expire_waiting(pool: &MySqlPool) -> Result<(), sqlx::Error> {
    let lapsed: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM pairing_requests          WHERE status = 'waiting' AND expires_at <= UTC_TIMESTAMP(3) LIMIT 100",
    )
    .fetch_all(pool)
    .await?;
    for id in lapsed {
        sqlx::query(
            "UPDATE pairing_requests SET status = 'expired' WHERE id = ? AND status = 'waiting'",
        )
        .bind(id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub struct NewPairing<'a> {
    pub id: Uuid,
    pub code: &'a str,
    pub poll_secret_hash: &'a [u8],
    pub install_id: Uuid,
    pub app_version: &'a str,
    pub hw_info: Value,
    pub hw_brand: &'a str,
    pub hw_model: &'a str,
    pub expires_at: PrimitiveDateTime,
}

pub async fn insert_pairing(pool: &MySqlPool, new: &NewPairing<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO pairing_requests \
         (id, code, poll_secret_hash, install_id, app_version, hw_info, hw_brand, hw_model, \
          expires_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(new.id)
    .bind(new.code)
    .bind(new.poll_secret_hash)
    .bind(new.install_id)
    .bind(new.app_version)
    .bind(Json(&new.hw_info))
    .bind(new.hw_brand)
    .bind(new.hw_model)
    .bind(new.expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct Pairing {
    pub poll_secret_hash: Vec<u8>,
    pub status: String,
    pub lapsed: i64,
    pub device_id: Option<Uuid>,
}

pub async fn lock_pairing(
    conn: &mut MySqlConnection,
    pairing_id: Uuid,
) -> Result<Option<Pairing>, sqlx::Error> {
    sqlx::query_as(
        "SELECT poll_secret_hash, status, \
                CAST(expires_at <= UTC_TIMESTAMP(3) AS SIGNED) AS lapsed, device_id \
         FROM pairing_requests WHERE id = ? FOR UPDATE",
    )
    .bind(pairing_id)
    .fetch_optional(conn)
    .await
}

pub async fn mark_expired(conn: &mut MySqlConnection, pairing_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE pairing_requests SET status = 'expired' WHERE id = ?")
        .bind(pairing_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Token lama otomatis tidak berlaku. None jika device sudah dicabut.
pub async fn replace_token(
    conn: &mut MySqlConnection,
    device_id: Uuid,
    token_hash: &[u8],
) -> Result<Option<(String, String)>, sqlx::Error> {
    let target: Option<(String, String)> = sqlx::query_as(
        "SELECT p.name, r.number FROM devices d \
         JOIN properties p ON p.id = d.property_id \
         JOIN rooms r ON r.property_id = d.property_id AND r.id = d.room_id \
         WHERE d.id = ? AND d.status = 'active' FOR UPDATE",
    )
    .bind(device_id)
    .fetch_optional(&mut *conn)
    .await?;
    if target.is_some() {
        sqlx::query("UPDATE devices SET token_hash = ? WHERE id = ?")
            .bind(token_hash)
            .bind(device_id)
            .execute(conn)
            .await?;
    }
    Ok(target)
}

pub async fn claimed_pairing_id(
    pool: &MySqlPool,
    scope: &DeviceScope,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM pairing_requests \
         WHERE property_id = ? AND device_id = ? AND status = 'claimed'",
    )
    .bind(scope.property_id())
    .bind(scope.device_id())
    .fetch_optional(pool)
    .await
}

pub async fn current_token_hash(
    conn: &mut MySqlConnection,
    scope: &DeviceScope,
) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar("SELECT token_hash FROM devices WHERE property_id = ? AND id = ? FOR UPDATE")
        .bind(scope.property_id())
        .bind(scope.device_id())
        .fetch_one(conn)
        .await
}

pub async fn mark_completed(
    conn: &mut MySqlConnection,
    pairing_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE pairing_requests SET status = 'completed' WHERE id = ? AND status = 'claimed'",
    )
    .bind(pairing_id)
    .execute(conn)
    .await?;
    Ok(())
}

// --- Device terautentikasi ----------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct TokenDevice {
    pub id: Uuid,
    pub property_id: Uuid,
    pub room_id: Uuid,
    pub status: String,
}

pub async fn find_by_token(
    pool: &MySqlPool,
    token_hash: &[u8],
) -> Result<Option<TokenDevice>, sqlx::Error> {
    sqlx::query_as("SELECT id, property_id, room_id, status FROM devices WHERE token_hash = ?")
        .bind(token_hash)
        .fetch_optional(pool)
        .await
}

pub async fn record_heartbeat(
    conn: &mut MySqlConnection,
    scope: &DeviceScope,
    app_version: &str,
    publish_no: u32,
    property_rev: u64,
    room_rev: u64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE devices SET last_seen_at = UTC_TIMESTAMP(3), app_version = ?, \
                applied_publish_no = ?, applied_property_rev = ?, applied_room_rev = ? \
         WHERE property_id = ? AND id = ?",
    )
    .bind(app_version)
    .bind(publish_no)
    .bind(property_rev)
    .bind(room_rev)
    .bind(scope.property_id())
    .bind(scope.device_id())
    .execute(conn)
    .await?;
    Ok(())
}

/// Perintah milik device lain atau yang sudah selesai tidak berubah.
pub async fn finish_command(
    conn: &mut MySqlConnection,
    scope: &DeviceScope,
    command_id: Uuid,
    status: &str,
    detail: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_commands SET status = ?, result = ?, done_at = UTC_TIMESTAMP(3) \
         WHERE property_id = ? AND device_id = ? AND id = ? \
           AND status IN ('pending', 'delivered')",
    )
    .bind(status)
    .bind(detail)
    .bind(scope.property_id())
    .bind(scope.device_id())
    .bind(command_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Dikirim ulang sampai TV melapor.
pub async fn deliver_commands(
    conn: &mut MySqlConnection,
    scope: &DeviceScope,
) -> Result<Vec<(Uuid, String)>, sqlx::Error> {
    let commands: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, type FROM device_commands \
         WHERE property_id = ? AND device_id = ? AND status IN ('pending', 'delivered') \
         ORDER BY created_at, id FOR UPDATE",
    )
    .bind(scope.property_id())
    .bind(scope.device_id())
    .fetch_all(&mut *conn)
    .await?;
    if !commands.is_empty() {
        sqlx::query(
            "UPDATE device_commands SET status = 'delivered' \
             WHERE property_id = ? AND device_id = ? AND status = 'pending'",
        )
        .bind(scope.property_id())
        .bind(scope.device_id())
        .execute(conn)
        .await?;
    }
    Ok(commands)
}

#[derive(sqlx::FromRow)]
pub struct Revisions {
    pub publish_no: u32,
    pub property_rev: u64,
    pub room_rev: u64,
}

pub async fn revisions(
    conn: &mut MySqlConnection,
    scope: &DeviceScope,
) -> Result<Revisions, sqlx::Error> {
    sqlx::query_as(
        "SELECT p.current_publish_no AS publish_no, p.live_rev AS property_rev, \
                r.live_rev AS room_rev \
         FROM properties p JOIN rooms r ON r.property_id = p.id \
         WHERE p.id = ? AND r.id = ?",
    )
    .bind(scope.property_id())
    .bind(scope.room_id())
    .fetch_one(conn)
    .await
}

/// Status langganan terbaru yang sudah dimulai.
pub async fn subscription_status(
    conn: &mut MySqlConnection,
    scope: &DeviceScope,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT status FROM subscriptions WHERE property_id = ? AND starts_on <= UTC_DATE() \
         ORDER BY starts_on DESC, id DESC LIMIT 1",
    )
    .bind(scope.property_id())
    .fetch_optional(conn)
    .await
}

/// Versi publish yang sedang berlaku, atau None jika belum pernah publish.
pub async fn published_snapshot(
    pool: &MySqlPool,
    scope: &DeviceScope,
) -> Result<Option<(u32, Value)>, sqlx::Error> {
    let row: Option<(u32, Json<Value>)> = sqlx::query_as(
        "SELECT v.version_no, v.snapshot FROM properties p \
         JOIN publish_versions v \
           ON v.property_id = p.id AND v.version_no = p.current_publish_no \
         WHERE p.id = ?",
    )
    .bind(scope.property_id())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(no, snapshot)| (no, snapshot.0)))
}

pub async fn unpublished_property(
    pool: &MySqlPool,
    scope: &DeviceScope,
) -> Result<SnapshotProperty, sqlx::Error> {
    let (name, kind, timezone): (String, String, String) =
        sqlx::query_as("SELECT name, type, timezone FROM properties WHERE id = ?")
            .bind(scope.property_id())
            .fetch_one(pool)
            .await?;
    Ok(SnapshotProperty {
        name,
        kind,
        timezone,
    })
}

pub async fn room(pool: &MySqlPool, scope: &DeviceScope) -> Result<(String, String), sqlx::Error> {
    sqlx::query_as("SELECT number, name FROM rooms WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(scope.room_id())
        .fetch_one(pool)
        .await
}

pub async fn active_stay(
    pool: &MySqlPool,
    scope: &DeviceScope,
) -> Result<Option<(Option<String>, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT guest_name, language FROM stays \
         WHERE property_id = ? AND room_id = ? AND checked_out_at IS NULL",
    )
    .bind(scope.property_id())
    .bind(scope.room_id())
    .fetch_optional(pool)
    .await
}

pub async fn device_profile(
    pool: &MySqlPool,
    scope: &DeviceScope,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT device_profile_id FROM devices WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(scope.device_id())
        .fetch_one(pool)
        .await
}

/// Sumber yang ditugaskan khusus ke kamar TV ini, sesuai urutan.
pub async fn room_source_ids(
    pool: &MySqlPool,
    scope: &DeviceScope,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT tv_source_id FROM tv_source_assignments \
         WHERE property_id = ? AND room_id = ? ORDER BY sort_order, id",
    )
    .bind(scope.property_id())
    .bind(scope.room_id())
    .fetch_all(pool)
    .await
}

pub async fn replace_capabilities(
    conn: &mut MySqlConnection,
    scope: &DeviceScope,
    capabilities: &[(&str, bool)],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM device_capabilities WHERE device_id = ?")
        .bind(scope.device_id())
        .execute(&mut *conn)
        .await?;
    for (name, value) in capabilities {
        sqlx::query(
            "INSERT INTO device_capabilities (device_id, capability, value) VALUES (?, ?, ?)",
        )
        .bind(scope.device_id())
        .bind(*name)
        .bind(*value)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
