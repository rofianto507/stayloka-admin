use std::collections::BTreeMap;

use serde_json::json;
use sqlx::{MySqlConnection, MySqlPool};
use time::{PrimitiveDateTime, format_description::well_known::Rfc3339};

use crate::{
    audit,
    error::ApiError,
    modules::{
        broadcast::{
            model::{ChannelCategory, Protocol, SnapshotChannel, SourceMode, TvSource},
            repo as broadcast_repo,
        },
        content::{
            media_repo,
            model::{ContentType, LayoutTemplate, MediaRef, MenuType},
            repo as content_repo,
        },
        publish::{
            repo,
            snapshot::{Snapshot, SnapshotContent, SnapshotMenu, SnapshotProperty, SnapshotTheme},
        },
    },
    tenancy::{Role, TenantScope},
};

fn stored<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T, ApiError> {
    serde_json::from_value(value).map_err(|e| ApiError::Internal(format!("data rusak: {e}")))
}

fn timestamp(value: Option<PrimitiveDateTime>) -> Result<Option<String>, ApiError> {
    value
        .map(|v| v.assume_utc().format(&Rfc3339))
        .transpose()
        .map_err(|e| ApiError::Internal(e.to_string()))
}

/// Menyusun snapshot dari draft saat ini. Menu dan konten nonaktif tidak ikut,
/// begitu juga isi menu yang nonaktif.
pub async fn build_draft(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    property: SnapshotProperty,
) -> Result<Snapshot, ApiError> {
    let media = media_repo::ready_by_id(conn, scope).await?;
    let find = |id: Option<uuid::Uuid>| id.and_then(|id| media.get(&id).cloned());
    let mut snapshot = Snapshot::empty(property);

    if let Some(theme) = content_repo::find_theme(conn, scope).await? {
        snapshot.theme = Some(SnapshotTheme {
            layout_template: LayoutTemplate::parse(&theme.layout_template)?,
            logo: find(theme.logo_media_id),
            background: find(theme.bg_media_id),
            colors: stored(theme.colors.0)?,
        });
    }
    for menu in content_repo::list_menus(conn, scope).await? {
        if menu.enabled {
            snapshot.menus.push(SnapshotMenu {
                id: menu.id,
                kind: MenuType::parse(&menu.kind)?,
                label: stored(menu.label.0)?,
                sort_order: menu.sort_order,
            });
        }
    }
    for content in content_repo::list_contents(conn, scope).await? {
        let menu_visible = content
            .menu_id
            .is_none_or(|id| snapshot.menus.iter().any(|m| m.id == id));
        if content.enabled && menu_visible {
            snapshot.contents.push(SnapshotContent {
                id: content.id,
                menu_id: content.menu_id,
                kind: ContentType::parse(&content.kind)?,
                title: stored(content.title.0)?,
                body: content.body.0,
                media: find(content.media_id),
                starts_at: timestamp(content.starts_at)?,
                ends_at: timestamp(content.ends_at)?,
                sort_order: content.sort_order,
            });
        }
    }
    add_broadcast(conn, scope, &mut snapshot, find).await?;
    Ok(snapshot)
}

/// Kanal, kategori, dan sumber TV (default properti serta per model TV).
async fn add_broadcast(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    snapshot: &mut Snapshot,
    find_media: impl Fn(Option<uuid::Uuid>) -> Option<MediaRef>,
) -> Result<(), ApiError> {
    for category in broadcast_repo::list_categories(conn, scope).await? {
        snapshot.channel_categories.push(ChannelCategory {
            id: category.id,
            name: category.name,
            sort_order: category.sort_order,
        });
    }
    for channel in broadcast_repo::list_channels(conn, scope).await? {
        if channel.enabled {
            snapshot.channels.push(SnapshotChannel {
                id: channel.id,
                category_id: channel.category_id,
                number: channel.number,
                name: channel.name,
                logo: find_media(channel.logo_media_id),
                stream_url: channel.stream_url,
                protocol: Protocol::parse(&channel.protocol)?,
            });
        }
    }
    for source in broadcast_repo::list_sources(conn, scope).await? {
        if source.enabled {
            snapshot.source_catalog.push(TvSource {
                id: source.id,
                mode: SourceMode::parse(&source.mode)?,
                label: source.label,
                config: source.config.0,
                sort_order: 0,
            });
        }
    }
    // Penugasan kamar tidak ikut snapshot: berlaku langsung lewat /live.
    let mut default_ids = Vec::new();
    let mut profile_ids: BTreeMap<uuid::Uuid, Vec<uuid::Uuid>> = BTreeMap::new();
    for row in broadcast_repo::list_assignments(conn, scope).await? {
        match row.device_profile_id {
            Some(profile) => profile_ids
                .entry(profile)
                .or_default()
                .push(row.tv_source_id),
            None if row.room_id.is_none() => default_ids.push(row.tv_source_id),
            None => {}
        }
    }
    snapshot.tv_sources = snapshot.resolve_sources(&default_ids);
    for (profile, ids) in profile_ids {
        let list = snapshot.resolve_sources(&ids);
        // Daftar yang semua sumbernya nonaktif jatuh kembali ke default.
        if !list.is_empty() {
            snapshot.profile_tv_sources.insert(profile, list);
        }
    }
    Ok(())
}

/// Menyimpan snapshot sebagai versi baru beserta daftar medianya.
async fn store_version(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    version_no: u32,
    mut snapshot: Snapshot,
    action: &str,
    detail: serde_json::Value,
) -> Result<(), ApiError> {
    let id = repo::insert_version(
        conn,
        scope,
        version_no,
        snapshot.schema_version,
        snapshot.canonical()?,
        &snapshot.checksum()?,
    )
    .await?;
    for media_id in snapshot.media_ids() {
        repo::insert_media(conn, id, media_id).await?;
    }
    broadcast_repo::bump_rooms_with_assignments(conn, scope).await?;
    audit::insert(
        conn,
        scope.audit(action, "publish_version", id, Some(detail)),
    )
    .await?;
    Ok(())
}

/// Satu transaksi: kunci properti, susun snapshot, simpan versi, naikkan nomor.
pub async fn publish(pool: &MySqlPool, scope: &TenantScope) -> Result<u32, ApiError> {
    scope.require(Role::Admin)?;
    let mut tx = pool.begin().await?;
    let (current, property) = repo::lock_property(&mut tx, scope)
        .await?
        .ok_or(ApiError::NotFound)?;
    let snapshot = build_draft(&mut tx, scope, property).await?;
    let version_no = current + 1;
    store_version(
        &mut tx,
        scope,
        version_no,
        snapshot,
        "publish.create",
        json!({ "versionNo": version_no }),
    )
    .await?;
    tx.commit().await?;
    Ok(version_no)
}

/// Rollback: snapshot lama diterbitkan ulang sebagai versi baru. Draft tidak diubah.
pub async fn republish(
    pool: &MySqlPool,
    scope: &TenantScope,
    source_no: u32,
) -> Result<u32, ApiError> {
    scope.require(Role::Admin)?;
    let mut tx = pool.begin().await?;
    let (current, _) = repo::lock_property(&mut tx, scope)
        .await?
        .ok_or(ApiError::NotFound)?;
    let source = repo::find_version(&mut tx, scope, source_no)
        .await?
        .ok_or(ApiError::NotFound)?;
    let version_no = current + 1;
    store_version(
        &mut tx,
        scope,
        version_no,
        stored(source)?,
        "publish.rollback",
        json!({ "versionNo": version_no, "sourceVersionNo": source_no }),
    )
    .await?;
    tx.commit().await?;
    Ok(version_no)
}
