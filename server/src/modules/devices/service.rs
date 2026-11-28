use serde_json::json;
use sqlx::MySqlPool;
use uuid::Uuid;

use crate::{
    audit,
    error::ApiError,
    modules::{devices::repo, rooms},
    tenancy::{Role, TenantScope},
};

/// Setelah klaim, TV punya waktu sekian untuk mengambil token dan memanggil `/config`.
pub const TOKEN_WINDOW_SECONDS: u32 = 10 * 60;

/// Satu transaksi: cek peran, kunci langganan, cek kuota, buat device.
pub async fn claim(
    pool: &MySqlPool,
    scope: &TenantScope,
    code: &str,
    room_id: Uuid,
) -> Result<Uuid, ApiError> {
    scope.require(Role::Admin)?;
    if let Some((brand, model)) = repo::waiting_hardware(pool, code).await? {
        repo::ensure_profile(pool, &brand, &model).await?;
    }
    let mut tx = pool.begin().await?;
    // Kunci langganan membuat klaim per properti bergantian, sehingga hitungan
    // kuota di bawah selalu melihat klaim sebelumnya (isolasi READ COMMITTED).
    let quota = repo::lock_current_quota(&mut tx, scope)
        .await?
        .ok_or(ApiError::NoActiveSubscription)?;
    rooms::repo::lock(&mut tx, scope, room_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let pairing = repo::lock_waiting_pairing(&mut tx, code)
        .await?
        .ok_or_else(|| {
            ApiError::Validation(
                "Kode tidak ditemukan atau sudah kedaluwarsa. Periksa kode di layar TV.".into(),
            )
        })?;

    for old in repo::active_devices_of_install(&mut tx, scope, pairing.install_id).await? {
        repo::revoke(&mut tx, scope, old).await?;
    }
    if repo::count_active(&mut tx, scope).await? >= i64::from(quota) {
        // Transaksi dibatalkan, termasuk pencabutan di atas.
        return Err(ApiError::QuotaExceeded);
    }

    let device_id = repo::insert_device(&mut tx, scope, room_id, &pairing).await?;
    repo::mark_claimed(
        &mut tx,
        scope,
        pairing.id,
        room_id,
        device_id,
        TOKEN_WINDOW_SECONDS,
    )
    .await?;
    audit::insert(
        &mut tx,
        scope.audit(
            "device.claim",
            "device",
            device_id,
            Some(json!({ "roomId": room_id })),
        ),
    )
    .await?;
    tx.commit().await?;
    Ok(device_id)
}

/// Aman diulang: mencabut TV yang sudah dicabut tidak mengubah apa pun.
pub async fn revoke(
    pool: &MySqlPool,
    scope: &TenantScope,
    device_id: Uuid,
) -> Result<(), ApiError> {
    scope.require(Role::Admin)?;
    let mut tx = pool.begin().await?;
    let status = repo::lock_device(&mut tx, scope, device_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if status != "revoked" {
        repo::revoke(&mut tx, scope, device_id).await?;
        audit::insert(
            &mut tx,
            scope.audit("device.revoke", "device", device_id, None),
        )
        .await?;
        tx.commit().await?;
    }
    Ok(())
}
