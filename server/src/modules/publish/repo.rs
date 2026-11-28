use serde_json::Value;
use sqlx::{MySqlConnection, MySqlPool, types::Json};
use time::PrimitiveDateTime;
use uuid::Uuid;

use crate::{modules::publish::snapshot::SnapshotProperty, tenancy::TenantScope};

/// Mengunci baris properti agar publish berjalan bergantian.
pub async fn lock_property(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Option<(u32, SnapshotProperty)>, sqlx::Error> {
    let row: Option<(u32, String, String, String)> = sqlx::query_as(
        "SELECT current_publish_no, name, type, timezone FROM properties WHERE id = ? FOR UPDATE",
    )
    .bind(scope.property_id())
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(no, name, kind, timezone)| {
        (
            no,
            SnapshotProperty {
                name,
                kind,
                timezone,
            },
        )
    }))
}

pub async fn insert_version(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    version_no: u32,
    schema_version: u32,
    snapshot: Value,
    checksum: &[u8],
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO publish_versions \
         (id, property_id, version_no, schema_version, snapshot, checksum, published_by) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(scope.property_id())
    .bind(version_no)
    .bind(schema_version)
    .bind(Json(snapshot))
    .bind(checksum)
    .bind(scope.user_id())
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE properties SET current_publish_no = ? WHERE id = ?")
        .bind(version_no)
        .bind(scope.property_id())
        .execute(conn)
        .await?;
    Ok(id)
}

#[derive(sqlx::FromRow)]
pub struct Version {
    pub version_no: u32,
    pub checksum: Vec<u8>,
    pub published_by_email: String,
    pub published_at: PrimitiveDateTime,
}

pub async fn list_versions(
    pool: &MySqlPool,
    scope: &TenantScope,
    limit: u32,
) -> Result<Vec<Version>, sqlx::Error> {
    sqlx::query_as(
        "SELECT v.version_no, v.checksum, u.email AS published_by_email, v.published_at \
         FROM publish_versions v JOIN users u ON u.id = v.published_by \
         WHERE v.property_id = ? ORDER BY v.version_no DESC LIMIT ?",
    )
    .bind(scope.property_id())
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn draft_property(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Option<SnapshotProperty>, sqlx::Error> {
    let row: Option<(String, String, String)> =
        sqlx::query_as("SELECT name, type, timezone FROM properties WHERE id = ?")
            .bind(scope.property_id())
            .fetch_optional(conn)
            .await?;
    Ok(row.map(|(name, kind, timezone)| SnapshotProperty {
        name,
        kind,
        timezone,
    }))
}

pub async fn find_version(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    version_no: u32,
) -> Result<Option<Value>, sqlx::Error> {
    let row: Option<Json<Value>> = sqlx::query_scalar(
        "SELECT snapshot FROM publish_versions WHERE property_id = ? AND version_no = ?",
    )
    .bind(scope.property_id())
    .bind(version_no)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|json| json.0))
}

/// Media yang dipakai versi publish tidak boleh dibersihkan.
pub async fn insert_media(
    conn: &mut MySqlConnection,
    publish_id: Uuid,
    media_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO publish_media (publish_id, media_id) VALUES (?, ?)")
        .bind(publish_id)
        .bind(media_id)
        .execute(conn)
        .await?;
    Ok(())
}
