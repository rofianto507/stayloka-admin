use serde_json::Value;
use sqlx::{MySqlConnection, types::Json};
use uuid::Uuid;

use crate::tenancy::TenantScope;

// --- Kategori ----------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Category {
    pub id: Uuid,
    pub name: String,
    pub sort_order: i32,
}

pub async fn list_categories(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Vec<Category>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, name, sort_order FROM channel_categories \
         WHERE property_id = ? ORDER BY sort_order, name, id",
    )
    .bind(scope.property_id())
    .fetch_all(conn)
    .await
}

pub async fn category_exists(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM channel_categories WHERE property_id = ? AND id = ? FOR UPDATE",
    )
    .bind(scope.property_id())
    .bind(id)
    .fetch_optional(conn)
    .await?;
    Ok(found.is_some())
}

pub async fn insert_category(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    name: &str,
    sort_order: i32,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO channel_categories (id, property_id, name, sort_order) VALUES (?, ?, ?, ?)",
    )
    .bind(id)
    .bind(scope.property_id())
    .bind(name)
    .bind(sort_order)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn update_category(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
    name: &str,
    sort_order: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE channel_categories SET name = ?, sort_order = ? WHERE property_id = ? AND id = ?",
    )
    .bind(name)
    .bind(sort_order)
    .bind(scope.property_id())
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_category(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM channel_categories WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

// --- Kanal -------------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Channel {
    pub id: Uuid,
    pub category_id: Option<Uuid>,
    pub number: u32,
    pub name: String,
    pub logo_media_id: Option<Uuid>,
    pub stream_url: String,
    pub protocol: String,
    pub enabled: bool,
}

pub async fn list_channels(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Vec<Channel>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, category_id, number, name, logo_media_id, stream_url, protocol, enabled \
         FROM channels WHERE property_id = ? ORDER BY number, id",
    )
    .bind(scope.property_id())
    .fetch_all(conn)
    .await
}

pub async fn channel_exists(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM channels WHERE property_id = ? AND id = ? FOR UPDATE")
            .bind(scope.property_id())
            .bind(id)
            .fetch_optional(conn)
            .await?;
    Ok(found.is_some())
}

pub struct ChannelInput<'a> {
    pub category_id: Option<Uuid>,
    pub number: u32,
    pub name: &'a str,
    pub logo_media_id: Option<Uuid>,
    pub stream_url: &'a str,
    pub protocol: &'static str,
    pub enabled: bool,
}

pub async fn insert_channel(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    input: &ChannelInput<'_>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO channels (id, property_id, category_id, number, name, logo_media_id, \
                               stream_url, protocol, enabled) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(scope.property_id())
    .bind(input.category_id)
    .bind(input.number)
    .bind(input.name)
    .bind(input.logo_media_id)
    .bind(input.stream_url)
    .bind(input.protocol)
    .bind(input.enabled)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn update_channel(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
    input: &ChannelInput<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE channels SET category_id = ?, number = ?, name = ?, logo_media_id = ?, \
                stream_url = ?, protocol = ?, enabled = ? \
         WHERE property_id = ? AND id = ?",
    )
    .bind(input.category_id)
    .bind(input.number)
    .bind(input.name)
    .bind(input.logo_media_id)
    .bind(input.stream_url)
    .bind(input.protocol)
    .bind(input.enabled)
    .bind(scope.property_id())
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_channel(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM channels WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

// --- Sumber TV ---------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Source {
    pub id: Uuid,
    pub mode: String,
    pub label: String,
    pub config: Json<Value>,
    pub enabled: bool,
}

pub async fn list_sources(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Vec<Source>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, mode, label, config, enabled FROM tv_sources \
         WHERE property_id = ? ORDER BY label, id",
    )
    .bind(scope.property_id())
    .fetch_all(conn)
    .await
}

pub async fn source_exists(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tv_sources WHERE property_id = ? AND id = ? FOR UPDATE")
            .bind(scope.property_id())
            .bind(id)
            .fetch_optional(conn)
            .await?;
    Ok(found.is_some())
}

pub struct SourceInput<'a> {
    pub mode: &'static str,
    pub label: &'a str,
    pub config: Value,
    pub enabled: bool,
}

pub async fn insert_source(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    input: SourceInput<'_>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tv_sources (id, property_id, mode, label, config, enabled) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(scope.property_id())
    .bind(input.mode)
    .bind(input.label)
    .bind(Json(input.config))
    .bind(input.enabled)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn update_source(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
    input: SourceInput<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE tv_sources SET mode = ?, label = ?, config = ?, enabled = ? \
         WHERE property_id = ? AND id = ?",
    )
    .bind(input.mode)
    .bind(input.label)
    .bind(Json(input.config))
    .bind(input.enabled)
    .bind(scope.property_id())
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_source(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM tv_sources WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

// --- Penugasan ---------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Assignment {
    pub tv_source_id: Uuid,
    pub scope: String,
    pub device_profile_id: Option<Uuid>,
    pub room_id: Option<Uuid>,
}

pub async fn list_assignments(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Vec<Assignment>, sqlx::Error> {
    sqlx::query_as(
        "SELECT tv_source_id, scope, device_profile_id, room_id FROM tv_source_assignments \
         WHERE property_id = ? ORDER BY scope, target_key, sort_order, id",
    )
    .bind(scope.property_id())
    .fetch_all(conn)
    .await
}

#[derive(Debug, Clone, Copy)]
pub enum Target {
    Property,
    Profile(Uuid),
    Room(Uuid),
}

impl Target {
    pub fn scope(self) -> &'static str {
        match self {
            Self::Property => "property",
            Self::Profile(_) => "profile",
            Self::Room(_) => "room",
        }
    }

    fn profile_id(self) -> Option<Uuid> {
        match self {
            Self::Profile(id) => Some(id),
            _ => None,
        }
    }

    fn room_id(self) -> Option<Uuid> {
        match self {
            Self::Room(id) => Some(id),
            _ => None,
        }
    }
}

pub async fn assigned_sources(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    target: Target,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT tv_source_id FROM tv_source_assignments \
         WHERE property_id = ? AND scope = ? \
           AND room_id <=> ? AND device_profile_id <=> ? \
         ORDER BY sort_order, id",
    )
    .bind(scope.property_id())
    .bind(target.scope())
    .bind(target.room_id())
    .bind(target.profile_id())
    .fetch_all(conn)
    .await
}

pub async fn replace_assignments(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    target: Target,
    source_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM tv_source_assignments \
         WHERE property_id = ? AND scope = ? \
           AND room_id <=> ? AND device_profile_id <=> ?",
    )
    .bind(scope.property_id())
    .bind(target.scope())
    .bind(target.room_id())
    .bind(target.profile_id())
    .execute(&mut *conn)
    .await?;
    for (order, source_id) in (1i32..).zip(source_ids) {
        sqlx::query(
            "INSERT INTO tv_source_assignments \
             (id, property_id, tv_source_id, scope, device_profile_id, room_id, sort_order) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::now_v7())
        .bind(scope.property_id())
        .bind(source_id)
        .bind(target.scope())
        .bind(target.profile_id())
        .bind(target.room_id())
        .bind(order)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Model TV yang dipakai properti ini. Profil global milik properti lain tidak terlihat.
#[derive(sqlx::FromRow)]
pub struct Profile {
    pub id: Uuid,
    pub brand: String,
    pub model: String,
    pub support_status: String,
}

pub async fn property_profiles(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<Vec<Profile>, sqlx::Error> {
    sqlx::query_as(
        "SELECT p.id, p.brand, p.model, p.support_status FROM device_profiles p \
         WHERE EXISTS (SELECT 1 FROM devices d \
                        WHERE d.property_id = ? AND d.device_profile_id = p.id) \
            OR EXISTS (SELECT 1 FROM tv_source_assignments a \
                        WHERE a.property_id = ? AND a.device_profile_id = p.id) \
         ORDER BY p.brand, p.model, p.id",
    )
    .bind(scope.property_id())
    .bind(scope.property_id())
    .fetch_all(conn)
    .await
}

/// Publish mengubah definisi sumber, jadi TV di kamar dengan daftar khusus
/// harus mengambil ulang `/live`.
pub async fn bump_rooms_with_assignments(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE rooms SET live_rev = live_rev + 1 \
         WHERE property_id = ? AND EXISTS \
               (SELECT 1 FROM tv_source_assignments a \
                 WHERE a.property_id = rooms.property_id AND a.room_id = rooms.id)",
    )
    .bind(scope.property_id())
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn bump_room(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    room_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE rooms SET live_rev = live_rev + 1 WHERE property_id = ? AND id = ?")
        .bind(scope.property_id())
        .bind(room_id)
        .execute(conn)
        .await?;
    Ok(())
}
