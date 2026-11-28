//! Upload gambar ke folder lokal. Alurnya meniru presigned URL, supaya CMS tidak
//! berubah saat penyimpanan diganti ke S3.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use sqlx::MySqlPool;
use uuid::Uuid;

use crate::{
    audit,
    auth::service::{new_token, token_hash},
    error::ApiError,
    modules::content::{media_repo, model::MediaRef},
    tenancy::{Role, TenantScope},
};

pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Gambar yang lebih besar berisiko menghabiskan memori STB.
pub const MAX_DIMENSION: u32 = 4096;
pub const UPLOAD_TTL_SECONDS: u32 = 10 * 60;

fn extension(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/webp" => Some("webp"),
        // SVG sengaja ditolak: bisa memuat skrip.
        _ => None,
    }
}

fn io_error(error: std::io::Error) -> ApiError {
    ApiError::Internal(format!("gagal mengakses penyimpanan media: {error}"))
}

/// `storage_key` selalu berasal dari database (`{uuid}/{uuid}.{ext}`).
pub fn file_path(media_dir: &Path, storage_key: &str) -> PathBuf {
    media_dir.join(storage_key)
}

fn upload_path(media_dir: &Path, storage_key: &str) -> PathBuf {
    media_dir.join(format!("{storage_key}.upload"))
}

pub struct UploadTicket {
    pub media_id: Uuid,
    pub token: String,
}

pub async fn start_upload(
    pool: &MySqlPool,
    scope: &TenantScope,
    mime: &str,
    size_bytes: u64,
) -> Result<UploadTicket, ApiError> {
    scope.require(Role::Admin)?;
    let extension = extension(mime)
        .ok_or_else(|| ApiError::Validation("Gunakan gambar PNG, JPG, atau WebP.".into()))?;
    if size_bytes == 0 || size_bytes > MAX_BYTES {
        return Err(ApiError::Validation("Ukuran gambar maksimal 5 MB.".into()));
    }
    let media_id = Uuid::now_v7();
    let storage_key = format!("{}/{media_id}.{extension}", scope.property_id());
    let token = new_token()?;
    let mut conn = pool.acquire().await?;
    media_repo::insert_pending(
        &mut conn,
        scope,
        media_repo::PendingUpload {
            id: media_id,
            storage_key: &storage_key,
            mime,
            size_bytes,
            upload_token_hash: &token_hash(&token),
            ttl_seconds: UPLOAD_TTL_SECONDS,
        },
    )
    .await?;
    Ok(UploadTicket { media_id, token })
}

/// Menyimpan ke berkas sementara. Berkas final tidak pernah ditulis dari sini,
/// sehingga upload yang terlambat tidak bisa mengganti gambar yang sudah diperiksa.
pub async fn receive_upload(
    pool: &MySqlPool,
    media_dir: &Path,
    media_id: Uuid,
    token: &str,
    bytes: &[u8],
) -> Result<(), ApiError> {
    let target = media_repo::find_upload_target(pool, media_id, &token_hash(token))
        .await?
        .ok_or(ApiError::NotFound)?;
    if bytes.len() as u64 != target.size_bytes {
        return Err(ApiError::Validation(
            "Ukuran file tidak sama dengan yang didaftarkan.".into(),
        ));
    }
    let destination = upload_path(media_dir, &target.storage_key);
    let parent = destination
        .parent()
        .ok_or_else(|| ApiError::Internal("lokasi media tidak valid".into()))?;
    tokio::fs::create_dir_all(parent).await.map_err(io_error)?;
    let partial = parent.join(format!("{}.part", Uuid::now_v7()));
    tokio::fs::write(&partial, bytes).await.map_err(io_error)?;
    tokio::fs::rename(&partial, &destination)
        .await
        .map_err(io_error)
}

/// Memeriksa isi file (bukan hanya nama atau header permintaan) lalu menandai `ready`.
fn inspect(bytes: &[u8], mime: &str) -> Result<(u32, u32), ApiError> {
    let broken = || ApiError::Validation("File bukan gambar yang valid.".into());
    let actual = match imagesize::image_type(bytes).map_err(|_| broken())? {
        imagesize::ImageType::Png => "image/png",
        imagesize::ImageType::Jpeg => "image/jpeg",
        imagesize::ImageType::Webp => "image/webp",
        _ => return Err(broken()),
    };
    if actual != mime {
        return Err(ApiError::Validation(
            "Isi file tidak sesuai dengan jenis gambarnya.".into(),
        ));
    }
    let size = imagesize::blob_size(bytes).map_err(|_| broken())?;
    let (width, height) = (size.width as u32, size.height as u32);
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(ApiError::Validation(format!(
            "Dimensi gambar maksimal {MAX_DIMENSION} x {MAX_DIMENSION} piksel."
        )));
    }
    Ok((width, height))
}

/// Aman diulang: media yang sudah `ready` dikembalikan apa adanya.
pub async fn complete(
    pool: &MySqlPool,
    media_dir: &Path,
    scope: &TenantScope,
    media_id: Uuid,
) -> Result<MediaRef, ApiError> {
    scope.require(Role::Admin)?;
    let mut tx = pool.begin().await?;
    let mut media = media_repo::lock(&mut tx, scope, media_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if let Some(ready) = media.to_ref() {
        return Ok(ready);
    }

    let destination = file_path(media_dir, &media.storage_key);
    tokio::fs::rename(upload_path(media_dir, &media.storage_key), &destination)
        .await
        .map_err(|_| ApiError::Validation("File belum diunggah.".into()))?;
    let bytes = tokio::fs::read(&destination).await.map_err(io_error)?;
    let checked = if bytes.len() as u64 == media.size_bytes {
        inspect(&bytes, &media.mime)
    } else {
        Err(ApiError::Validation("Ukuran file tidak sesuai.".into()))
    };
    let (width, height) = match checked {
        Ok(size) => size,
        Err(error) => {
            tokio::fs::remove_file(&destination)
                .await
                .map_err(io_error)?;
            return Err(error);
        }
    };

    let digest = Sha256::digest(&bytes).to_vec();
    media_repo::mark_ready(&mut tx, scope, media_id, &digest, width, height).await?;
    audit::insert(&mut tx, scope.audit("media.ready", "media", media_id, None)).await?;
    tx.commit().await?;

    media.status = "ready".into();
    media.sha256 = Some(digest);
    media.width = Some(width);
    media.height = Some(height);
    media
        .to_ref()
        .ok_or_else(|| ApiError::Internal("media siap tidak lengkap".into()))
}
