//! Bentuk data konten sesuai kontrak TV v0.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::error::ApiError;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq)]
pub struct LocalizedText {
    pub id: String,
    #[serde(default)]
    pub en: String,
}

impl LocalizedText {
    /// Bahasa Indonesia wajib; bahasa Inggris yang kosong diisi teks Indonesia.
    pub fn cleaned(&self, field: &str, max: usize) -> Result<Self, ApiError> {
        let id = self.id.trim().to_owned();
        let en = match self.en.trim() {
            "" => id.clone(),
            en => en.to_owned(),
        };
        if id.is_empty() {
            return Err(invalid(format!("{field} (Bahasa Indonesia) belum diisi.")));
        }
        if id.chars().count() > max || en.chars().count() > max {
            return Err(invalid(format!("{field} maksimal {max} karakter.")));
        }
        Ok(Self { id, en })
    }
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::Validation(message.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MenuType {
    Info,
    Facilities,
    Wifi,
    Promo,
    Apps,
    Tv,
}

impl MenuType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Facilities => "facilities",
            Self::Wifi => "wifi",
            Self::Promo => "promo",
            Self::Apps => "apps",
            Self::Tv => "tv",
        }
    }

    /// Untuk nilai yang dibaca dari database.
    pub fn parse(value: &str) -> Result<Self, ApiError> {
        match value {
            "info" => Ok(Self::Info),
            "facilities" => Ok(Self::Facilities),
            "wifi" => Ok(Self::Wifi),
            "promo" => Ok(Self::Promo),
            "apps" => Ok(Self::Apps),
            "tv" => Ok(Self::Tv),
            other => Err(ApiError::Internal(format!(
                "MenuType tidak dikenal: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContentType {
    Page,
    Banner,
    Promo,
    Facility,
    Contact,
    Wifi,
    AppShortcut,
}

impl ContentType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Banner => "banner",
            Self::Promo => "promo",
            Self::Facility => "facility",
            Self::Contact => "contact",
            Self::Wifi => "wifi",
            Self::AppShortcut => "app_shortcut",
        }
    }

    /// Untuk nilai yang dibaca dari database.
    pub fn parse(value: &str) -> Result<Self, ApiError> {
        match value {
            "page" => Ok(Self::Page),
            "banner" => Ok(Self::Banner),
            "promo" => Ok(Self::Promo),
            "facility" => Ok(Self::Facility),
            "contact" => Ok(Self::Contact),
            "wifi" => Ok(Self::Wifi),
            "app_shortcut" => Ok(Self::AppShortcut),
            other => Err(ApiError::Internal(format!(
                "ContentType tidak dikenal: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutTemplate {
    Hotel,
    Villa,
}

impl LayoutTemplate {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hotel => "hotel",
            Self::Villa => "villa",
        }
    }

    /// Untuk nilai yang dibaca dari database.
    pub fn parse(value: &str) -> Result<Self, ApiError> {
        match value {
            "hotel" => Ok(Self::Hotel),
            "villa" => Ok(Self::Villa),
            other => Err(ApiError::Internal(format!(
                "LayoutTemplate tidak dikenal: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ThemeColors {
    pub primary: String,
    pub accent: String,
    pub background: String,
}

impl ThemeColors {
    pub fn cleaned(&self) -> Result<Self, ApiError> {
        let color = |value: &str| {
            let valid = value.len() == 7
                && value.starts_with('#')
                && value[1..].bytes().all(|b| b.is_ascii_hexdigit());
            if valid {
                Ok(value.to_ascii_uppercase())
            } else {
                Err(invalid("Warna harus berformat #RRGGBB."))
            }
        };
        Ok(Self {
            primary: color(&self.primary)?,
            accent: color(&self.accent)?,
            background: color(&self.background)?,
        })
    }
}

/// Memeriksa `body` sesuai tipe dan membuang field yang tidak dikenal.
pub fn clean_body(kind: ContentType, body: &Value) -> Result<Value, ApiError> {
    let field = |name: &str, min: usize, max: usize| -> Result<String, ApiError> {
        let value = body
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| invalid(format!("Isian {name} belum ada.")))?;
        let length = value.chars().count();
        if length < min || length > max {
            return Err(invalid(format!(
                "Isian {name} harus {min} sampai {max} karakter."
            )));
        }
        Ok(value.to_owned())
    };
    Ok(match kind {
        // Kata sandi Wi-Fi boleh kosong (jaringan terbuka) dan tidak dipangkas.
        ContentType::Wifi => json!({
            "ssid": field("ssid", 1, 64)?,
            "password": field("password", 0, 64)?,
        }),
        ContentType::AppShortcut => {
            let package = field("packageName", 3, 200)?;
            let valid = package.contains('.')
                && package
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_');
            if !valid {
                return Err(invalid(
                    "Nama paket aplikasi belum benar, contoh: com.contoh.app.",
                ));
            }
            json!({ "packageName": package })
        }
        ContentType::Contact => json!({ "phone": field("phone", 1, 40)?.trim() }),
        _ => {
            let text: LocalizedText = body
                .get("text")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .ok_or_else(|| invalid("Isi teks belum ada."))?;
            json!({ "text": text.cleaned("Isi teks", 4000)? })
        }
    })
}

/// Gambar. Di dalam snapshot `url` berisi kunci penyimpanan; alamat penuh
/// disusun saat dikirim, sehingga domain media bisa diganti tanpa publish ulang.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MediaRef {
    pub id: uuid::Uuid,
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub mime: String,
    pub width: u32,
    pub height: u32,
}

impl MediaRef {
    pub fn with_base(mut self, base: &str) -> Self {
        self.url = format!("{}/{}", base.trim_end_matches('/'), self.url);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `as_str` (disimpan di database) harus sama dengan bentuk JSON-nya.
    #[test]
    fn database_text_matches_json() {
        macro_rules! check {
            ($($value:expr),+) => {$(
                assert_eq!(serde_json::to_value($value).unwrap(), $value.as_str());
            )+};
        }
        check!(
            MenuType::Info,
            MenuType::Facilities,
            MenuType::Wifi,
            MenuType::Promo
        );
        check!(
            MenuType::Apps,
            MenuType::Tv,
            LayoutTemplate::Hotel,
            LayoutTemplate::Villa
        );
        check!(ContentType::Page, ContentType::Banner, ContentType::Promo);
        check!(
            ContentType::Facility,
            ContentType::Contact,
            ContentType::Wifi
        );
        check!(ContentType::AppShortcut);
    }
}
