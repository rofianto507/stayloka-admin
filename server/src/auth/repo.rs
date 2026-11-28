//! Repository akun dan sesi. Keduanya global, tidak terikat tenant.

use sqlx::{MySqlConnection, MySqlPool};
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub struct Credentials {
    pub id: Uuid,
    pub password_hash: String,
    pub status: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SessionUser {
    pub id: Uuid,
    pub email: String,
    pub is_platform_admin: bool,
}

pub async fn find_credentials(
    pool: &MySqlPool,
    email: &str,
) -> Result<Option<Credentials>, sqlx::Error> {
    sqlx::query_as("SELECT id, password_hash, status FROM users WHERE email = ?")
        .bind(email)
        .fetch_optional(pool)
        .await
}

pub async fn insert_user(
    conn: &mut MySqlConnection,
    email: &str,
    password_hash: &str,
    is_platform_admin: bool,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, is_platform_admin) VALUES (?, ?, ?, ?)",
    )
    .bind(id)
    .bind(email)
    .bind(password_hash)
    .bind(is_platform_admin)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn insert_session(
    conn: &mut MySqlConnection,
    user_id: Uuid,
    token_hash: &[u8],
    ttl_seconds: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO user_sessions (id, user_id, token_hash, expires_at) \
         VALUES (?, ?, ?, UTC_TIMESTAMP(3) + INTERVAL ? SECOND)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(token_hash)
    .bind(ttl_seconds)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn find_session_user(
    pool: &MySqlPool,
    token_hash: &[u8],
) -> Result<Option<SessionUser>, sqlx::Error> {
    sqlx::query_as(
        "SELECT u.id, u.email, u.is_platform_admin \
         FROM user_sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = ? AND s.revoked_at IS NULL \
           AND s.expires_at > UTC_TIMESTAMP(3) AND u.status = 'active'",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await
}

pub async fn revoke_session(pool: &MySqlPool, token_hash: &[u8]) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE user_sessions SET revoked_at = UTC_TIMESTAMP(3) \
         WHERE token_hash = ? AND revoked_at IS NULL",
    )
    .bind(token_hash)
    .execute(pool)
    .await?;
    Ok(())
}
