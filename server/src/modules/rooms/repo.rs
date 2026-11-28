use sqlx::{MySqlConnection, MySqlPool};
use uuid::Uuid;

use crate::tenancy::TenantScope;

#[derive(sqlx::FromRow)]
pub struct Room {
    pub id: Uuid,
    pub number: String,
    pub name: String,
    pub device_count: i64,
}

pub async fn list(pool: &MySqlPool, scope: &TenantScope) -> Result<Vec<Room>, sqlx::Error> {
    sqlx::query_as(
        "SELECT r.id, r.number, r.name, \
                (SELECT COUNT(*) FROM devices d \
                  WHERE d.property_id = r.property_id AND d.room_id = r.id \
                    AND d.status = 'active') AS device_count \
         FROM rooms r WHERE r.property_id = ? \
         ORDER BY r.number, r.id",
    )
    .bind(scope.property_id())
    .fetch_all(pool)
    .await
}

/// Mengunci baris kamar. None jika kamar bukan milik properti ini.
pub async fn lock(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    room_id: Uuid,
) -> Result<Option<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT number, name FROM rooms WHERE property_id = ? AND id = ? FOR UPDATE")
        .bind(scope.property_id())
        .bind(room_id)
        .fetch_optional(conn)
        .await
}

pub async fn insert(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    number: &str,
    name: &str,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO rooms (id, property_id, number, name) VALUES (?, ?, ?, ?)")
        .bind(id)
        .bind(scope.property_id())
        .bind(number)
        .bind(name)
        .execute(conn)
        .await?;
    Ok(id)
}

/// Menaikkan `live_rev` agar TV di kamar mengambil ulang `/live`.
pub async fn update(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    room_id: Uuid,
    number: &str,
    name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE rooms SET number = ?, name = ?, live_rev = live_rev + 1 \
         WHERE property_id = ? AND id = ?",
    )
    .bind(number)
    .bind(name)
    .bind(scope.property_id())
    .bind(room_id)
    .execute(conn)
    .await?;
    Ok(())
}
