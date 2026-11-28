use serde_json::json;
use sqlx::{MySqlConnection, MySqlPool};
use time::{PrimitiveDateTime, format_description::well_known::Rfc3339};

use crate::{
    audit,
    error::ApiError,
    modules::{
        content::{
            media_repo,
            model::{ContentType, LayoutTemplate, MenuType},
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
    Ok(snapshot)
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
