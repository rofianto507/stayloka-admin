//! Isi yang dibaca TV lewat `/tv/v1/config`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::ApiError,
    modules::content::model::{
        ContentType, LayoutTemplate, LocalizedText, MediaRef, MenuType, ThemeColors,
    },
};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotProperty {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub timezone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotTheme {
    pub layout_template: LayoutTemplate,
    pub colors: ThemeColors,
    pub logo: Option<MediaRef>,
    pub background: Option<MediaRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMenu {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub kind: MenuType,
    pub label: LocalizedText,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotContent {
    pub id: Uuid,
    pub menu_id: Option<Uuid>,
    #[serde(rename = "type")]
    pub kind: ContentType,
    pub title: LocalizedText,
    #[schema(value_type = Object)]
    pub body: Value,
    pub media: Option<MediaRef>,
    /// RFC 3339 UTC. Konten berjadwal disaring di TV.
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub sort_order: i32,
}

/// Kanal dan sumber TV diberi tipe di tahap 4.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u32,
    pub property: SnapshotProperty,
    pub theme: Option<SnapshotTheme>,
    pub menus: Vec<SnapshotMenu>,
    pub contents: Vec<SnapshotContent>,
    #[schema(value_type = Vec<Object>)]
    pub channel_categories: Vec<Value>,
    #[schema(value_type = Vec<Object>)]
    pub channels: Vec<Value>,
    #[schema(value_type = Vec<Object>)]
    pub tv_sources: Vec<Value>,
}

impl Snapshot {
    pub fn empty(property: SnapshotProperty) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            property,
            theme: None,
            menus: Vec::new(),
            contents: Vec::new(),
            channel_categories: Vec::new(),
            channels: Vec::new(),
            tv_sources: Vec::new(),
        }
    }

    fn media_refs(&mut self) -> impl Iterator<Item = &mut MediaRef> {
        let theme = self
            .theme
            .iter_mut()
            .flat_map(|t| t.logo.iter_mut().chain(t.background.iter_mut()));
        theme.chain(self.contents.iter_mut().filter_map(|c| c.media.as_mut()))
    }

    /// Semua media yang dirujuk, tanpa duplikat.
    pub fn media_ids(&mut self) -> BTreeSet<Uuid> {
        self.media_refs().map(|m| m.id).collect()
    }

    /// Mengubah kunci penyimpanan menjadi alamat yang bisa diunduh TV.
    pub fn set_media_base(&mut self, base: &str) {
        for media in self.media_refs() {
            *media = media.clone().with_base(base);
        }
    }

    /// JSON dengan kunci terurut, supaya checksum tetap sama walau database
    /// (MySQL) menyusun ulang kunci saat menyimpan.
    pub fn canonical(&self) -> Result<Value, ApiError> {
        serde_json::to_value(self).map_err(|e| ApiError::Internal(e.to_string()))
    }

    pub fn checksum(&self) -> Result<Vec<u8>, ApiError> {
        Ok(Sha256::digest(self.canonical()?.to_string().as_bytes()).to_vec())
    }
}
