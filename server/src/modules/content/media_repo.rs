use std::collections::HashMap;

use sqlx::{MySqlConnection, MySqlPool};
use uuid::Uuid;

use crate::{modules::content::model::MediaRef, tenancy::TenantScope};

pub struct PendingUpload<'a> {
    pub id: Uuid,
    pub storage_key: &'a str,
    pub mime: &'a str,
    pub size_bytes: u64,
    pub upload_token_hash: &'a [u8],
    pub ttl_seconds: u32,
}

pub async fn insert_pending(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    upload: PendingUpload<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO media (id, property_id, storage_key, mime, size_bytes, upload_token_hash, \
                            upload_expires_at) \
         VALUES (?, ?, ?, ?, ?, ?, UTC_TIMESTAMP(3) + INTERVAL ? SECOND)",
    )
    .bind(upload.id)
    .bind(scope.property_id())
    .bind(upload.storage_key)
    .bind(upload.mime)
    .bind(upload.size_bytes)
    .bind(upload.upload_token_hash)
    .bind(upload.ttl_seconds)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct UploadTarget {
    pub storage_key: String,
    pub size_bytes: u64,
}

/// Dipakai route upload tanpa sesi: token adalah buktinya, seperti presigned URL.
pub async fn find_upload_target(
    pool: &MySqlPool,
    media_id: Uuid,
    token_hash: &[u8],
) -> Result<Option<UploadTarget>, sqlx::Error> {
    sqlx::query_as(
        "SELECT storage_key, size_bytes FROM media \
         WHERE id = ? AND upload_token_hash = ? AND status = 'pending' \
           AND upload_expires_at > UTC_TIMESTAMP(3)",
    )
    .bind(media_id)
    .bind(token_hash)
    .fetch_optional(pool)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Media {
    pub id: Uuid,
    pub storage_key: String,
    pub sha256: Option<Vec<u8>>,
    pub size_bytes: u64,
    pub mime: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub status: String,
}

impl Media {
    /// None selama belum `ready`.
    pub fn to_ref(&self) -> Option<MediaRef> {
        if self.status != "ready" {
            return None;
        }
        Some(MediaRef {
            id: self.id,
            url: self.storage_key.clone(),
            sha256: self
                .sha256
                .as_ref()?
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            size_bytes: self.size_bytes,
            mime: self.mime.clone(),
            width: self.width?,
            height: self.height?,
        })
    }
}

pub async fn lock(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    media_id: Uuid,
) -> Result<Option<Media>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, storage_key, sha256, size_bytes, mime, width, height, status \
         FROM media WHERE property_id = ? AND id = ? FOR UPDATE",
    )
    .bind(scope.property_id())
    .bind(media_id)
    .fetch_optional(conn)
    .await
}

pub async fn mark_ready(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    media_id: Uuid,
    sha256: &[u8],
    width: u32,
    height: u32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE media SET status = 'ready', sha256 = ?, width = ?, height = ? \
         WHERE property_id = ? AND id = ?",
    )
    .bind(sha256)
    .bind(width)
    .bind(height)
    .bind(scope.property_id())
    .bind(media_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Semua media siap pakai milik properti, dipetakan per id.
pub async fn ready_by_id(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<HashMap<Uuid, MediaRef>, sqlx::Error> {
    let rows: Vec<Media> = sqlx::query_as(
        "SELECT id, storage_key, sha256, size_bytes, mime, width, height, status \
         FROM media WHERE property_id = ? AND status = 'ready'",
    )
    .bind(scope.property_id())
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .filter_map(|m| m.to_ref().map(|r| (m.id, r)))
        .collect())
}

/// MIME media yang boleh disajikan ke publik.
pub async fn public_mime(
    pool: &MySqlPool,
    storage_key: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT mime FROM media WHERE storage_key = ? AND status = 'ready'")
        .bind(storage_key)
        .fetch_optional(pool)
        .await
}
