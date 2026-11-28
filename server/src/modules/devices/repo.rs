//! Sisi CMS. Semua fungsi data properti memakai TenantScope.

use sqlx::{MySqlConnection, MySqlPool};
use time::PrimitiveDateTime;
use uuid::Uuid;

use crate::tenancy::TenantScope;

#[derive(sqlx::FromRow)]
pub struct Device {
    pub id: Uuid,
    pub room_id: Uuid,
    pub room_number: String,
    pub brand: Option<String>,
    pub model: Option<String>,
    pub support_status: Option<String>,
    pub app_version: String,
    pub status: String,
    pub online: i64,
    pub last_seen_at: Option<PrimitiveDateTime>,
    pub applied_publish_no: Option<u32>,
}

/// `online_window_seconds`: batas umur heartbeat. Status offline tidak disimpan.
pub async fn list(
    pool: &MySqlPool,
    scope: &TenantScope,
    online_window_seconds: u32,
) -> Result<Vec<Device>, sqlx::Error> {
    sqlx::query_as(
        "SELECT d.id, d.room_id, r.number AS room_number, p.brand, p.model, p.support_status, \
                d.app_version, d.status, \
                CAST(d.status = 'active' AND d.last_seen_at IS NOT NULL \
                     AND d.last_seen_at > UTC_TIMESTAMP(3) - INTERVAL ? SECOND AS SIGNED) AS online, \
                d.last_seen_at, d.applied_publish_no \
         FROM devices d \
         JOIN rooms r ON r.property_id = d.property_id AND r.id = d.room_id \
         LEFT JOIN device_profiles p ON p.id = d.device_profile_id \
         WHERE d.property_id = ? \
         ORDER BY d.status, r.number, d.id",
    )
    .bind(online_window_seconds)
    .bind(scope.property_id())
    .fetch_all(pool)
    .await
}

/// Mengunci langganan yang berlaku hari ini (tanggal UTC) dan mengembalikan kuota TV.
/// Jika lebih dari satu, yang tanggal mulainya paling baru.
pub async fn lock_current_quota(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Option<u32>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT tv_quota FROM subscriptions \
         WHERE property_id = ? AND status IN ('trial', 'active') \
           AND UTC_DATE() BETWEEN starts_on AND ends_on \
         ORDER BY starts_on DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(scope.property_id())
    .fetch_optional(conn)
    .await
}

#[derive(sqlx::FromRow)]
pub struct WaitingPairing {
    pub id: Uuid,
    pub install_id: Uuid,
    pub app_version: String,
    pub hw_brand: String,
    pub hw_model: String,
}

/// Pairing yang menunggu belum milik properti mana pun; kodenya bukti kepemilikan.
pub async fn lock_waiting_pairing(
    conn: &mut MySqlConnection,
    code: &str,
) -> Result<Option<WaitingPairing>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, install_id, app_version, hw_brand, hw_model FROM pairing_requests \
         WHERE active_code = ? AND expires_at > UTC_TIMESTAMP(3) FOR UPDATE",
    )
    .bind(code)
    .fetch_optional(conn)
    .await
}

/// TV yang dipasangkan ulang menggantikan pendaftaran lamanya di properti yang sama.
/// Sengaja tidak menyentuh properti lain.
pub async fn active_devices_of_install(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    install_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM devices \
         WHERE property_id = ? AND install_id = ? AND status = 'active' FOR UPDATE",
    )
    .bind(scope.property_id())
    .bind(install_id)
    .fetch_all(conn)
    .await
}

pub async fn count_active(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE property_id = ? AND status = 'active'")
        .bind(scope.property_id())
        .fetch_one(conn)
        .await
}

/// Model TV dari pairing yang masih menunggu, dibaca tanpa kunci.
pub async fn waiting_hardware(
    pool: &MySqlPool,
    code: &str,
) -> Result<Option<(String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT hw_brand, hw_model FROM pairing_requests          WHERE active_code = ? AND expires_at > UTC_TIMESTAMP(3)",
    )
    .bind(code)
    .fetch_optional(pool)
    .await
}

/// Profil perangkat bersifat global; model baru dicatat sebagai `untested`.
/// Dijalankan di luar transaksi klaim supaya kuncinya tidak menahan properti lain.
pub async fn ensure_profile(pool: &MySqlPool, brand: &str, model: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_profiles (id, brand, model) VALUES (?, ?, ?)          ON DUPLICATE KEY UPDATE brand = brand",
    )
    .bind(Uuid::now_v7())
    .bind(brand)
    .bind(model)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn insert_device(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    room_id: Uuid,
    pairing: &WaitingPairing,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO devices          (id, property_id, room_id, device_profile_id, install_id, app_version)          VALUES (?, ?, ?,                  (SELECT id FROM device_profiles WHERE brand = ? AND model = ?), ?, ?)",
    )
    .bind(id)
    .bind(scope.property_id())
    .bind(room_id)
    .bind(&pairing.hw_brand)
    .bind(&pairing.hw_model)
    .bind(pairing.install_id)
    .bind(&pairing.app_version)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn mark_claimed(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    pairing_id: Uuid,
    room_id: Uuid,
    device_id: Uuid,
    token_window_seconds: u32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE pairing_requests \
         SET status = 'claimed', property_id = ?, room_id = ?, device_id = ?, \
             expires_at = UTC_TIMESTAMP(3) + INTERVAL ? SECOND \
         WHERE id = ?",
    )
    .bind(scope.property_id())
    .bind(room_id)
    .bind(device_id)
    .bind(token_window_seconds)
    .bind(pairing_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn lock_device(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    device_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT status FROM devices WHERE property_id = ? AND id = ? FOR UPDATE")
        .bind(scope.property_id())
        .bind(device_id)
        .fetch_optional(conn)
        .await
}

/// Hash token dipertahankan, supaya TV menerima `device_revoked`, bukan `unauthorized`.
pub async fn revoke(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    device_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE devices SET status = 'revoked' WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(device_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE pairing_requests SET status = 'expired' \
         WHERE property_id = ? AND device_id = ? AND status = 'claimed'",
    )
    .bind(scope.property_id())
    .bind(device_id)
    .execute(conn)
    .await?;
    Ok(())
}
