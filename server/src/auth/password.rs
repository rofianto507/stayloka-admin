use std::sync::LazyLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

use crate::error::ApiError;

pub const MIN_LENGTH: u64 = 10;
pub const MAX_LENGTH: u64 = 128;

/// Dipakai saat email tidak ditemukan, supaya waktu respons login tetap serupa.
static DUMMY_HASH: LazyLock<String> =
    LazyLock::new(|| hash_blocking("stayloka-dummy-password").expect("hash dummy"));

fn hash_blocking(password: &str) -> Result<String, ApiError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| ApiError::Internal(format!("gagal membuat hash: {e}")))
}

/// argon2 memakai banyak CPU, jadi dijalankan di luar worker async.
pub async fn hash(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || hash_blocking(&password))
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?
}

/// `stored` bernilai None jika akun tidak ada; hasilnya selalu false.
pub async fn verify(password: String, stored: Option<String>) -> Result<bool, ApiError> {
    tokio::task::spawn_blocking(move || {
        let exists = stored.is_some();
        let stored = stored.unwrap_or_else(|| DUMMY_HASH.clone());
        let parsed = PasswordHash::new(&stored)
            .map_err(|e| ApiError::Internal(format!("hash tersimpan rusak: {e}")))?;
        let matches = Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok();
        Ok(exists && matches)
    })
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?
}
