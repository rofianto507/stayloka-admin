use serde_json::Value;
use sqlx::{MySql, MySqlPool, Transaction};
use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};
use uuid::Uuid;

use crate::{
    audit,
    error::ApiError,
    modules::content::{
        media_repo,
        model::{ContentType, LayoutTemplate, LocalizedText, MenuType, ThemeColors, clean_body},
        repo,
    },
    tenancy::{Role, TenantScope},
};

const MAX_MENUS: usize = 30;
const MAX_CONTENTS: usize = 500;

/// Semua perubahan draft: cek peran, lalu kunci properti.
async fn begin_edit<'a>(
    pool: &'a MySqlPool,
    scope: &TenantScope,
) -> Result<Transaction<'a, MySql>, ApiError> {
    scope.require(Role::Admin)?;
    let mut tx = pool.begin().await?;
    repo::lock_draft(&mut tx, scope).await?;
    Ok(tx)
}

async fn finish_edit(
    mut tx: Transaction<'_, MySql>,
    scope: &TenantScope,
    action: &str,
    entity: &str,
    entity_id: Uuid,
) -> Result<(), ApiError> {
    audit::insert(&mut tx, scope.audit(action, entity, entity_id, None)).await?;
    tx.commit().await?;
    Ok(())
}

/// Media milik properti lain dianggap tidak ada.
async fn require_ready_media(
    tx: &mut Transaction<'_, MySql>,
    scope: &TenantScope,
    media_id: Option<Uuid>,
) -> Result<(), ApiError> {
    let Some(media_id) = media_id else {
        return Ok(());
    };
    let media = media_repo::lock(tx, scope, media_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if media.status != "ready" {
        return Err(ApiError::Validation(
            "Gambar belum selesai diunggah.".into(),
        ));
    }
    Ok(())
}

pub struct ThemeDraft {
    pub layout_template: LayoutTemplate,
    pub colors: ThemeColors,
    pub logo_media_id: Option<Uuid>,
    pub background_media_id: Option<Uuid>,
}

pub async fn save_theme(
    pool: &MySqlPool,
    scope: &TenantScope,
    draft: ThemeDraft,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    let colors = serde_json::to_value(draft.colors.cleaned()?)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    require_ready_media(&mut tx, scope, draft.logo_media_id).await?;
    require_ready_media(&mut tx, scope, draft.background_media_id).await?;
    repo::save_theme(
        &mut tx,
        scope,
        draft.layout_template.as_str(),
        colors,
        draft.logo_media_id,
        draft.background_media_id,
    )
    .await?;
    finish_edit(tx, scope, "theme.save", "theme", scope.property_id()).await
}

pub struct MenuDraft {
    pub kind: MenuType,
    pub label: LocalizedText,
    pub sort_order: i32,
    pub enabled: bool,
}

fn menu_input(draft: MenuDraft) -> Result<repo::MenuInput, ApiError> {
    let label = draft.label.cleaned("Nama menu", 60)?;
    Ok(repo::MenuInput {
        kind: draft.kind.as_str(),
        label: to_json(&label)?,
        sort_order: draft.sort_order,
        enabled: draft.enabled,
    })
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<Value, ApiError> {
    serde_json::to_value(value).map_err(|e| ApiError::Internal(e.to_string()))
}

pub async fn create_menu(
    pool: &MySqlPool,
    scope: &TenantScope,
    draft: MenuDraft,
) -> Result<Uuid, ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if repo::list_menus(&mut tx, scope).await?.len() >= MAX_MENUS {
        return Err(ApiError::Conflict(format!("Maksimal {MAX_MENUS} menu.")));
    }
    let id = repo::insert_menu(&mut tx, scope, menu_input(draft)?).await?;
    finish_edit(tx, scope, "menu.create", "menu", id).await?;
    Ok(id)
}

pub async fn update_menu(
    pool: &MySqlPool,
    scope: &TenantScope,
    menu_id: Uuid,
    draft: MenuDraft,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::menu_exists(&mut tx, scope, menu_id).await? {
        return Err(ApiError::NotFound);
    }
    repo::update_menu(&mut tx, scope, menu_id, menu_input(draft)?).await?;
    finish_edit(tx, scope, "menu.update", "menu", menu_id).await
}

pub async fn delete_menu(
    pool: &MySqlPool,
    scope: &TenantScope,
    menu_id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::menu_exists(&mut tx, scope, menu_id).await? {
        return Err(ApiError::NotFound);
    }
    repo::delete_menu(&mut tx, scope, menu_id)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_foreign_key_violation() => ApiError::Conflict(
                "Menu masih berisi konten. Pindahkan atau hapus kontennya dulu.".into(),
            ),
            _ => ApiError::Database(e),
        })?;
    finish_edit(tx, scope, "menu.delete", "menu", menu_id).await
}

pub struct ContentDraft {
    pub menu_id: Option<Uuid>,
    pub kind: ContentType,
    pub title: LocalizedText,
    pub body: Value,
    pub media_id: Option<Uuid>,
    pub starts_at: Option<OffsetDateTime>,
    pub ends_at: Option<OffsetDateTime>,
    pub sort_order: i32,
    pub enabled: bool,
}

/// Disimpan sebagai UTC dengan presisi detik.
fn to_utc(value: Option<OffsetDateTime>) -> Option<PrimitiveDateTime> {
    value.map(|v| {
        let v = v.to_offset(UtcOffset::UTC);
        let time = v.time().replace_nanosecond(0).unwrap_or(v.time());
        PrimitiveDateTime::new(v.date(), time)
    })
}

/// Memeriksa referensi dan isi sebelum disimpan.
async fn content_input(
    tx: &mut Transaction<'_, MySql>,
    scope: &TenantScope,
    draft: ContentDraft,
) -> Result<repo::ContentInput, ApiError> {
    if let Some(menu_id) = draft.menu_id
        && !repo::menu_exists(tx, scope, menu_id).await?
    {
        return Err(ApiError::NotFound);
    }
    require_ready_media(tx, scope, draft.media_id).await?;
    let (starts_at, ends_at) = (to_utc(draft.starts_at), to_utc(draft.ends_at));
    if let (Some(start), Some(end)) = (starts_at, ends_at)
        && end <= start
    {
        return Err(ApiError::Validation(
            "Waktu selesai harus sesudah waktu mulai.".into(),
        ));
    }
    Ok(repo::ContentInput {
        menu_id: draft.menu_id,
        kind: draft.kind.as_str(),
        title: to_json(&draft.title.cleaned("Judul", 160)?)?,
        body: clean_body(draft.kind, &draft.body)?,
        media_id: draft.media_id,
        starts_at,
        ends_at,
        sort_order: draft.sort_order,
        enabled: draft.enabled,
    })
}

pub async fn create_content(
    pool: &MySqlPool,
    scope: &TenantScope,
    draft: ContentDraft,
) -> Result<Uuid, ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if repo::list_contents(&mut tx, scope).await?.len() >= MAX_CONTENTS {
        return Err(ApiError::Conflict(format!(
            "Maksimal {MAX_CONTENTS} konten."
        )));
    }
    let input = content_input(&mut tx, scope, draft).await?;
    let id = repo::insert_content(&mut tx, scope, input).await?;
    finish_edit(tx, scope, "content.create", "content", id).await?;
    Ok(id)
}

pub async fn update_content(
    pool: &MySqlPool,
    scope: &TenantScope,
    content_id: Uuid,
    draft: ContentDraft,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::content_exists(&mut tx, scope, content_id).await? {
        return Err(ApiError::NotFound);
    }
    let input = content_input(&mut tx, scope, draft).await?;
    repo::update_content(&mut tx, scope, content_id, input).await?;
    finish_edit(tx, scope, "content.update", "content", content_id).await
}

pub async fn delete_content(
    pool: &MySqlPool,
    scope: &TenantScope,
    content_id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::content_exists(&mut tx, scope, content_id).await? {
        return Err(ApiError::NotFound);
    }
    repo::delete_content(&mut tx, scope, content_id).await?;
    finish_edit(tx, scope, "content.delete", "content", content_id).await
}
