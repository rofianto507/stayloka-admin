use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};
use sqlx::{MySql, MySqlPool, Transaction};
use uuid::Uuid;

use crate::{
    audit,
    error::ApiError,
    modules::{
        broadcast::{
            m3u,
            model::{Protocol, SourceMode, clean_source_config, clean_stream_url},
            repo::{self, Target},
        },
        content::{media_repo, repo as content_repo},
        rooms,
    },
    tenancy::{Role, TenantScope},
};

const MAX_CATEGORIES: usize = 50;
const MAX_CHANNELS: usize = 1000;
const MAX_SOURCES: usize = 30;
const MAX_ASSIGNED: usize = 10;
pub const MAX_M3U_BYTES: usize = 1024 * 1024;

/// Sama seperti konten: cek peran, lalu kunci properti agar bergantian dengan publish.
async fn begin_edit<'a>(
    pool: &'a MySqlPool,
    scope: &TenantScope,
) -> Result<Transaction<'a, MySql>, ApiError> {
    scope.require(Role::Admin)?;
    let mut tx = pool.begin().await?;
    content_repo::lock_draft(&mut tx, scope).await?;
    Ok(tx)
}

async fn finish_edit(
    mut tx: Transaction<'_, MySql>,
    scope: &TenantScope,
    action: &str,
    entity: &str,
    entity_id: Uuid,
    detail: Option<Value>,
) -> Result<(), ApiError> {
    audit::insert(&mut tx, scope.audit(action, entity, entity_id, detail)).await?;
    tx.commit().await?;
    Ok(())
}

fn name_of(value: &str, field: &str, max: usize) -> Result<String, ApiError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return Err(ApiError::Validation(format!(
            "{field} harus 1 sampai {max} karakter."
        )));
    }
    Ok(value.to_owned())
}

fn in_use(message: &'static str) -> impl Fn(sqlx::Error) -> ApiError {
    move |error| match error.as_database_error() {
        Some(db) if db.is_foreign_key_violation() => ApiError::Conflict(message.into()),
        _ => ApiError::Database(error),
    }
}

fn limit(count: usize, max: usize, what: &str) -> Result<(), ApiError> {
    if count >= max {
        return Err(ApiError::Conflict(format!("Maksimal {max} {what}.")));
    }
    Ok(())
}

// --- Kategori ----------------------------------------------------------------

pub async fn create_category(
    pool: &MySqlPool,
    scope: &TenantScope,
    name: &str,
    sort_order: i32,
) -> Result<Uuid, ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    limit(
        repo::list_categories(&mut tx, scope).await?.len(),
        MAX_CATEGORIES,
        "kategori",
    )?;
    let name = name_of(name, "Nama kategori", 60)?;
    let id = repo::insert_category(&mut tx, scope, &name, sort_order).await?;
    finish_edit(tx, scope, "category.create", "channel_category", id, None).await?;
    Ok(id)
}

pub async fn update_category(
    pool: &MySqlPool,
    scope: &TenantScope,
    id: Uuid,
    name: &str,
    sort_order: i32,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::category_exists(&mut tx, scope, id).await? {
        return Err(ApiError::NotFound);
    }
    let name = name_of(name, "Nama kategori", 60)?;
    repo::update_category(&mut tx, scope, id, &name, sort_order).await?;
    finish_edit(tx, scope, "category.update", "channel_category", id, None).await
}

pub async fn delete_category(
    pool: &MySqlPool,
    scope: &TenantScope,
    id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::category_exists(&mut tx, scope, id).await? {
        return Err(ApiError::NotFound);
    }
    repo::delete_category(&mut tx, scope, id)
        .await
        .map_err(in_use(
            "Kategori masih berisi kanal. Pindahkan atau hapus kanalnya dulu.",
        ))?;
    finish_edit(tx, scope, "category.delete", "channel_category", id, None).await
}

// --- Kanal -------------------------------------------------------------------

pub struct ChannelDraft {
    pub category_id: Option<Uuid>,
    pub number: u32,
    pub name: String,
    pub logo_media_id: Option<Uuid>,
    pub stream_url: String,
    pub protocol: Protocol,
    pub enabled: bool,
}

fn duplicate_number(error: sqlx::Error) -> ApiError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => {
            ApiError::Conflict("Nomor kanal ini sudah dipakai.".into())
        }
        _ => ApiError::Database(error),
    }
}

/// `id` None berarti membuat kanal baru. Referensi milik properti lain = 404.
pub async fn save_channel(
    pool: &MySqlPool,
    scope: &TenantScope,
    id: Option<Uuid>,
    draft: ChannelDraft,
) -> Result<Uuid, ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    match id {
        Some(id) => {
            if !repo::channel_exists(&mut tx, scope, id).await? {
                return Err(ApiError::NotFound);
            }
        }
        None => limit(
            repo::list_channels(&mut tx, scope).await?.len(),
            MAX_CHANNELS,
            "kanal",
        )?,
    }
    if let Some(category) = draft.category_id
        && !repo::category_exists(&mut tx, scope, category).await?
    {
        return Err(ApiError::NotFound);
    }
    if let Some(media_id) = draft.logo_media_id {
        let media = media_repo::lock(&mut tx, scope, media_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        if media.status != "ready" {
            return Err(ApiError::Validation(
                "Gambar belum selesai diunggah.".into(),
            ));
        }
    }
    let name = name_of(&draft.name, "Nama kanal", 120)?;
    let url = clean_stream_url(draft.protocol, &draft.stream_url)?;
    let input = repo::ChannelInput {
        category_id: draft.category_id,
        number: draft.number,
        name: &name,
        logo_media_id: draft.logo_media_id,
        stream_url: &url,
        protocol: draft.protocol.as_str(),
        enabled: draft.enabled,
    };
    let (action, saved) = match id {
        Some(id) => {
            repo::update_channel(&mut tx, scope, id, &input)
                .await
                .map_err(duplicate_number)?;
            ("channel.update", id)
        }
        None => (
            "channel.create",
            repo::insert_channel(&mut tx, scope, &input)
                .await
                .map_err(duplicate_number)?,
        ),
    };
    finish_edit(tx, scope, action, "channel", saved, None).await?;
    Ok(saved)
}

pub async fn delete_channel(
    pool: &MySqlPool,
    scope: &TenantScope,
    id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::channel_exists(&mut tx, scope, id).await? {
        return Err(ApiError::NotFound);
    }
    repo::delete_channel(&mut tx, scope, id).await?;
    finish_edit(tx, scope, "channel.delete", "channel", id, None).await
}

pub struct ImportResult {
    pub imported: u32,
    pub skipped: Vec<m3u::Skipped>,
}

/// Aman diulang: alamat yang sudah ada dilewati. Semua atau tidak sama sekali.
pub async fn import_m3u(
    pool: &MySqlPool,
    scope: &TenantScope,
    content: &str,
) -> Result<ImportResult, ApiError> {
    scope.require(Role::Admin)?;
    if content.len() > MAX_M3U_BYTES {
        return Err(ApiError::Validation("File M3U maksimal 1 MB.".into()));
    }
    let (entries, mut skipped) = m3u::parse(content);
    if entries.is_empty() {
        return Err(ApiError::Validation(
            "Tidak ada kanal yang bisa dibaca dari file ini.".into(),
        ));
    }

    let mut tx = begin_edit(pool, scope).await?;
    let existing = repo::list_channels(&mut tx, scope).await?;
    let mut numbers: HashSet<u32> = existing.iter().map(|c| c.number).collect();
    let mut urls: HashSet<String> = existing.into_iter().map(|c| c.stream_url).collect();
    let mut categories: HashMap<String, Uuid> = repo::list_categories(&mut tx, scope)
        .await?
        .into_iter()
        .map(|c| (c.name.to_lowercase(), c.id))
        .collect();

    let mut imported = 0;
    let mut next_number = 1;
    for entry in entries {
        if urls.contains(&entry.url) {
            skipped.push(m3u::Skipped {
                line: entry.line,
                reason: "alamat sudah ada",
            });
            continue;
        }
        if numbers.len() >= MAX_CHANNELS {
            skipped.push(m3u::Skipped {
                line: entry.line,
                reason: "batas jumlah kanal tercapai",
            });
            continue;
        }
        let number = match entry.number.filter(|n| !numbers.contains(n)) {
            Some(number) => number,
            None => {
                while numbers.contains(&next_number) {
                    next_number += 1;
                }
                next_number
            }
        };
        let category_id = match &entry.group {
            None => None,
            Some(group) => match categories.get(&group.to_lowercase()) {
                Some(id) => Some(*id),
                None if categories.len() < MAX_CATEGORIES => {
                    let order = categories.len() as i32 + 1;
                    let id = repo::insert_category(&mut tx, scope, group, order).await?;
                    categories.insert(group.to_lowercase(), id);
                    Some(id)
                }
                None => None,
            },
        };
        repo::insert_channel(
            &mut tx,
            scope,
            &repo::ChannelInput {
                category_id,
                number,
                name: &entry.name,
                logo_media_id: None,
                stream_url: &entry.url,
                protocol: entry.protocol.as_str(),
                enabled: true,
            },
        )
        .await?;
        numbers.insert(number);
        urls.insert(entry.url);
        imported += 1;
    }
    skipped.sort_by_key(|s| s.line);
    finish_edit(
        tx,
        scope,
        "channel.import",
        "property",
        scope.property_id(),
        Some(json!({ "imported": imported, "skipped": skipped.len() })),
    )
    .await?;
    Ok(ImportResult { imported, skipped })
}

// --- Sumber TV ---------------------------------------------------------------

pub struct SourceDraft {
    pub mode: SourceMode,
    pub label: String,
    pub config: Value,
    pub enabled: bool,
}

pub async fn save_source(
    pool: &MySqlPool,
    scope: &TenantScope,
    id: Option<Uuid>,
    draft: SourceDraft,
) -> Result<Uuid, ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    match id {
        Some(id) => {
            if !repo::source_exists(&mut tx, scope, id).await? {
                return Err(ApiError::NotFound);
            }
        }
        None => limit(
            repo::list_sources(&mut tx, scope).await?.len(),
            MAX_SOURCES,
            "sumber TV",
        )?,
    }
    let label = name_of(&draft.label, "Nama sumber", 60)?;
    let input = repo::SourceInput {
        mode: draft.mode.as_str(),
        label: &label,
        config: clean_source_config(draft.mode, &draft.config)?,
        enabled: draft.enabled,
    };
    let (action, saved) = match id {
        Some(id) => {
            repo::update_source(&mut tx, scope, id, input).await?;
            ("tv_source.update", id)
        }
        None => (
            "tv_source.create",
            repo::insert_source(&mut tx, scope, input).await?,
        ),
    };
    finish_edit(tx, scope, action, "tv_source", saved, None).await?;
    Ok(saved)
}

pub async fn delete_source(
    pool: &MySqlPool,
    scope: &TenantScope,
    id: Uuid,
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if !repo::source_exists(&mut tx, scope, id).await? {
        return Err(ApiError::NotFound);
    }
    repo::delete_source(&mut tx, scope, id)
        .await
        .map_err(in_use(
            "Sumber ini masih dipakai di penugasan. Lepaskan penugasannya dulu.",
        ))?;
    finish_edit(tx, scope, "tv_source.delete", "tv_source", id, None).await
}

// --- Penugasan ---------------------------------------------------------------

/// Mengganti seluruh daftar satu sasaran; urutan sesuai urutan ID.
/// Daftar kosong menghapus penugasan. Sasaran kamar langsung berlaku.
pub async fn assign(
    pool: &MySqlPool,
    scope: &TenantScope,
    target: Target,
    source_ids: &[Uuid],
) -> Result<(), ApiError> {
    let mut tx = begin_edit(pool, scope).await?;
    if source_ids.len() > MAX_ASSIGNED {
        return Err(ApiError::Validation(format!(
            "Maksimal {MAX_ASSIGNED} sumber dalam satu daftar."
        )));
    }
    if source_ids.iter().collect::<HashSet<_>>().len() != source_ids.len() {
        return Err(ApiError::Validation(
            "Satu sumber hanya boleh dipilih sekali.".into(),
        ));
    }
    let target_id = match target {
        Target::Property => scope.property_id(),
        Target::Room(room_id) => {
            rooms::repo::lock(&mut tx, scope, room_id)
                .await?
                .ok_or(ApiError::NotFound)?;
            room_id
        }
        Target::Profile(profile_id) => {
            let known = repo::property_profiles(&mut tx, scope).await?;
            if !known.iter().any(|p| p.id == profile_id) {
                return Err(ApiError::NotFound);
            }
            profile_id
        }
    };
    for source_id in source_ids {
        if !repo::source_exists(&mut tx, scope, *source_id).await? {
            return Err(ApiError::NotFound);
        }
    }
    if repo::assigned_sources(&mut tx, scope, target).await? == source_ids {
        return Ok(());
    }
    repo::replace_assignments(&mut tx, scope, target, source_ids).await?;
    if let Target::Room(room_id) = target {
        repo::bump_room(&mut tx, scope, room_id).await?;
    }
    finish_edit(
        tx,
        scope,
        "tv_source.assign",
        target.scope(),
        target_id,
        Some(json!({ "sources": source_ids })),
    )
    .await
}
