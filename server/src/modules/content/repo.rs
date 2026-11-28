use serde_json::Value;
use sqlx::{MySqlConnection, types::Json};
use time::PrimitiveDateTime;
use uuid::Uuid;

use crate::tenancy::TenantScope;

/// Mengunci baris properti, sehingga perubahan draft dan publish bergantian dan
/// snapshot tidak pernah berisi draft setengah jadi.
pub async fn lock_draft(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT id FROM properties WHERE id = ? FOR UPDATE")
        .bind(scope.property_id())
        .fetch_one(conn)
        .await?;
    Ok(())
}

// --- Tema --------------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Theme {
    pub layout_template: String,
    pub colors: Json<Value>,
    pub logo_media_id: Option<Uuid>,
    pub bg_media_id: Option<Uuid>,
}

pub async fn find_theme(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Option<Theme>, sqlx::Error> {
    sqlx::query_as(
        "SELECT layout_template, colors, logo_media_id, bg_media_id \
         FROM themes WHERE property_id = ?",
    )
    .bind(scope.property_id())
    .fetch_optional(conn)
    .await
}

pub async fn save_theme(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    layout_template: &str,
    colors: Value,
    logo_media_id: Option<Uuid>,
    bg_media_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO themes (property_id, layout_template, colors, logo_media_id, bg_media_id) \
         VALUES (?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE layout_template = VALUES(layout_template), \
             colors = VALUES(colors), logo_media_id = VALUES(logo_media_id), \
             bg_media_id = VALUES(bg_media_id)",
    )
    .bind(scope.property_id())
    .bind(layout_template)
    .bind(Json(colors))
    .bind(logo_media_id)
    .bind(bg_media_id)
    .execute(conn)
    .await?;
    Ok(())
}

// --- Menu --------------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Menu {
    pub id: Uuid,
    pub kind: String,
    pub label: Json<Value>,
    pub sort_order: i32,
    pub enabled: bool,
}

pub async fn list_menus(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Vec<Menu>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, type AS kind, label, sort_order, enabled FROM menus \
         WHERE property_id = ? ORDER BY sort_order, id",
    )
    .bind(scope.property_id())
    .fetch_all(conn)
    .await
}

pub async fn menu_exists(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    menu_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM menus WHERE property_id = ? AND id = ? FOR UPDATE")
            .bind(scope.property_id())
            .bind(menu_id)
            .fetch_optional(conn)
            .await?;
    Ok(found.is_some())
}

pub struct MenuInput {
    pub kind: &'static str,
    pub label: Value,
    pub sort_order: i32,
    pub enabled: bool,
}

pub async fn insert_menu(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    input: MenuInput,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO menus (id, property_id, type, label, sort_order, enabled) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(scope.property_id())
    .bind(input.kind)
    .bind(Json(input.label))
    .bind(input.sort_order)
    .bind(input.enabled)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn update_menu(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    menu_id: Uuid,
    input: MenuInput,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE menus SET type = ?, label = ?, sort_order = ?, enabled = ? \
         WHERE property_id = ? AND id = ?",
    )
    .bind(input.kind)
    .bind(Json(input.label))
    .bind(input.sort_order)
    .bind(input.enabled)
    .bind(scope.property_id())
    .bind(menu_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_menu(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    menu_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM menus WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(menu_id)
        .execute(conn)
        .await?;
    Ok(())
}

// --- Konten ------------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Content {
    pub id: Uuid,
    pub menu_id: Option<Uuid>,
    pub kind: String,
    pub title: Json<Value>,
    pub body: Json<Value>,
    pub media_id: Option<Uuid>,
    pub starts_at: Option<PrimitiveDateTime>,
    pub ends_at: Option<PrimitiveDateTime>,
    pub sort_order: i32,
    pub enabled: bool,
}

pub async fn list_contents(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Vec<Content>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, menu_id, type AS kind, title, body, media_id, starts_at, ends_at, \
                sort_order, enabled \
         FROM contents WHERE property_id = ? ORDER BY sort_order, id",
    )
    .bind(scope.property_id())
    .fetch_all(conn)
    .await
}

pub async fn content_exists(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    content_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM contents WHERE property_id = ? AND id = ? FOR UPDATE")
            .bind(scope.property_id())
            .bind(content_id)
            .fetch_optional(conn)
            .await?;
    Ok(found.is_some())
}

pub struct ContentInput {
    pub menu_id: Option<Uuid>,
    pub kind: &'static str,
    pub title: Value,
    pub body: Value,
    pub media_id: Option<Uuid>,
    pub starts_at: Option<PrimitiveDateTime>,
    pub ends_at: Option<PrimitiveDateTime>,
    pub sort_order: i32,
    pub enabled: bool,
}

pub async fn insert_content(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    input: ContentInput,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO contents (id, property_id, menu_id, type, title, body, media_id, \
                               starts_at, ends_at, sort_order, enabled) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(scope.property_id())
    .bind(input.menu_id)
    .bind(input.kind)
    .bind(Json(input.title))
    .bind(Json(input.body))
    .bind(input.media_id)
    .bind(input.starts_at)
    .bind(input.ends_at)
    .bind(input.sort_order)
    .bind(input.enabled)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn update_content(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    content_id: Uuid,
    input: ContentInput,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE contents SET menu_id = ?, type = ?, title = ?, body = ?, media_id = ?, \
                starts_at = ?, ends_at = ?, sort_order = ?, enabled = ? \
         WHERE property_id = ? AND id = ?",
    )
    .bind(input.menu_id)
    .bind(input.kind)
    .bind(Json(input.title))
    .bind(Json(input.body))
    .bind(input.media_id)
    .bind(input.starts_at)
    .bind(input.ends_at)
    .bind(input.sort_order)
    .bind(input.enabled)
    .bind(scope.property_id())
    .bind(content_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_content(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    content_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM contents WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(content_id)
        .execute(conn)
        .await?;
    Ok(())
}
