use sha2::{Digest, Sha256};
use sqlx::MySqlPool;

use crate::{audit, auth::password, auth::repo, error::ApiError};

pub const SESSION_TTL_SECONDS: i64 = 12 * 60 * 60;

/// Token acak 256 bit dalam bentuk hex.
pub fn new_token() -> Result<String, ApiError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Database hanya menyimpan SHA-256 dari token.
pub fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

/// Mengembalikan token sesi untuk dipasang sebagai cookie.
pub async fn login(pool: &MySqlPool, email: &str, password: String) -> Result<String, ApiError> {
    let found = repo::find_credentials(pool, &normalize_email(email)).await?;
    let stored = found.as_ref().map(|c| c.password_hash.clone());
    let password_ok = password::verify(password, stored).await?;

    let user = match found {
        Some(user) if password_ok && user.status == "active" => user,
        _ => return Err(ApiError::InvalidCredentials),
    };

    let token = new_token()?;
    let mut tx = pool.begin().await?;
    repo::insert_session(&mut tx, user.id, &token_hash(&token), SESSION_TTL_SECONDS).await?;
    audit::insert(
        &mut tx,
        audit::Entry {
            organization_id: None,
            property_id: None,
            actor_user_id: Some(user.id),
            action: "auth.login",
            entity: "user",
            entity_id: Some(user.id),
            detail: None,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(token)
}
