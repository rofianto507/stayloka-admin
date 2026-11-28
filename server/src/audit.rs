//! Repository `audit_logs`. Aplikasi hanya boleh INSERT dan SELECT.

use sqlx::{MySqlConnection, types::Json};
use uuid::Uuid;

pub struct Entry<'a> {
    pub organization_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub actor_user_id: Option<Uuid>,
    pub action: &'a str,
    pub entity: &'a str,
    pub entity_id: Option<Uuid>,
    pub detail: Option<serde_json::Value>,
}

pub async fn insert(conn: &mut MySqlConnection, entry: Entry<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_logs \
         (id, organization_id, property_id, actor_user_id, action, entity, entity_id, detail) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(Uuid::now_v7())
    .bind(entry.organization_id)
    .bind(entry.property_id)
    .bind(entry.actor_user_id)
    .bind(entry.action)
    .bind(entry.entity)
    .bind(entry.entity_id)
    .bind(entry.detail.map(Json))
    .execute(conn)
    .await?;
    Ok(())
}
