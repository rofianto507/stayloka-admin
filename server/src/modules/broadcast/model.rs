//! Bentuk data siaran sesuai kontrak TV v0.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{error::ApiError, modules::content::model::MediaRef};

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::Validation(message.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Udp,
    Hls,
    Http,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Udp => "udp",
            Self::Hls => "hls",
            Self::Http => "http",
        }
    }

    pub fn parse(value: &str) -> Result<Self, ApiError> {
        match value {
            "udp" => Ok(Self::Udp),
            "hls" => Ok(Self::Hls),
            "http" => Ok(Self::Http),
            other => Err(ApiError::Internal(format!(
                "protokol tidak dikenal: {other}"
            ))),
        }
    }

    /// Menebak protokol dari alamat; None jika skemanya tidak didukung.
    pub fn guess(url: &str) -> Option<Self> {
        let lower = url.to_ascii_lowercase();
        if lower.starts_with("udp://") {
            Some(Self::Udp)
        } else if lower.starts_with("http://") || lower.starts_with("https://") {
            let path = lower.split(['?', '#']).next().unwrap_or_default();
            Some(if path.ends_with(".m3u8") {
                Self::Hls
            } else {
                Self::Http
            })
        } else {
            None
        }
    }
}

/// Alamat harus cocok dengan protokolnya. Isinya tidak pernah dibuka server.
pub fn clean_stream_url(protocol: Protocol, url: &str) -> Result<String, ApiError> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let prefixes: &[&str] = match protocol {
        Protocol::Udp => &["udp://"],
        Protocol::Hls | Protocol::Http => &["http://", "https://"],
    };
    let valid = url.len() <= 1000
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && prefixes
            .iter()
            .any(|p| lower.starts_with(p) && url.len() > p.len());
    if valid {
        Ok(url.to_owned())
    } else {
        Err(invalid(match protocol {
            Protocol::Udp => "Alamat UDP harus diawali udp:// dan tanpa spasi.",
            _ => "Alamat harus diawali http:// atau https:// dan tanpa spasi.",
        }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum SourceMode {
    Tuner,
    Iptv,
    Hdmi,
    App,
}

impl SourceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tuner => "TUNER",
            Self::Iptv => "IPTV",
            Self::Hdmi => "HDMI",
            Self::App => "APP",
        }
    }

    pub fn parse(value: &str) -> Result<Self, ApiError> {
        match value {
            "TUNER" => Ok(Self::Tuner),
            "IPTV" => Ok(Self::Iptv),
            "HDMI" => Ok(Self::Hdmi),
            "APP" => Ok(Self::App),
            other => Err(ApiError::Internal(format!(
                "mode sumber tidak dikenal: {other}"
            ))),
        }
    }
}

/// `config` per mode: IPTV `{}`, TUNER `{packageName?}`, APP `{packageName}`,
/// HDMI `{inputId?}`. Field lain dibuang.
pub fn clean_source_config(mode: SourceMode, config: &Value) -> Result<Value, ApiError> {
    let text = |name: &str| {
        config
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let package = || -> Result<Option<&str>, ApiError> {
        match text("packageName") {
            None => Ok(None),
            Some(name)
                if name.len() <= 200
                    && name.contains('.')
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_') =>
            {
                Ok(Some(name))
            }
            Some(_) => Err(invalid(
                "Nama paket aplikasi belum benar, contoh: com.contoh.app.",
            )),
        }
    };
    let mut cleaned = Map::new();
    match mode {
        SourceMode::Iptv => {}
        SourceMode::Tuner => {
            if let Some(name) = package()? {
                cleaned.insert("packageName".into(), name.into());
            }
        }
        SourceMode::App => {
            let name = package()?.ok_or_else(|| invalid("Isi nama paket aplikasinya."))?;
            cleaned.insert("packageName".into(), name.into());
        }
        SourceMode::Hdmi => {
            if let Some(input) = text("inputId") {
                if input.len() > 200 {
                    return Err(invalid("ID input HDMI terlalu panjang."));
                }
                cleaned.insert("inputId".into(), input.into());
            }
        }
    }
    Ok(Value::Object(cleaned))
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChannelCategory {
    pub id: Uuid,
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotChannel {
    pub id: Uuid,
    pub category_id: Option<Uuid>,
    pub number: u32,
    pub name: String,
    pub logo: Option<MediaRef>,
    pub stream_url: String,
    pub protocol: Protocol,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TvSource {
    pub id: Uuid,
    pub mode: SourceMode,
    pub label: String,
    #[schema(value_type = serde_json::Value)]
    pub config: Value,
    /// Urutan di dalam daftar tempat sumber ini dipakai.
    pub sort_order: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn database_text_matches_json() {
        for mode in [
            SourceMode::Tuner,
            SourceMode::Iptv,
            SourceMode::Hdmi,
            SourceMode::App,
        ] {
            assert_eq!(serde_json::to_value(mode).unwrap(), mode.as_str());
        }
        for protocol in [Protocol::Udp, Protocol::Hls, Protocol::Http] {
            assert_eq!(serde_json::to_value(protocol).unwrap(), protocol.as_str());
        }
    }

    #[test]
    fn stream_url_must_match_protocol() {
        assert!(clean_stream_url(Protocol::Udp, "udp://@239.0.0.1:1234").is_ok());
        assert!(clean_stream_url(Protocol::Hls, "https://a.test/x.m3u8").is_ok());
        for (protocol, url) in [
            (Protocol::Udp, "http://a.test"),
            (Protocol::Http, "file:///etc/passwd"),
            (Protocol::Http, "javascript:alert(1)"),
            (Protocol::Http, "http://"),
            (Protocol::Http, "http://a.test/a b"),
        ] {
            assert!(clean_stream_url(protocol, url).is_err(), "{url}");
        }
    }

    #[test]
    fn source_config_keeps_only_known_fields() {
        let input = json!({ "packageName": "com.tv.app", "inputId": "HDMI1", "x": 1 });
        let of = |mode| clean_source_config(mode, &input).unwrap();
        assert_eq!(of(SourceMode::Iptv), json!({}));
        assert_eq!(of(SourceMode::App), json!({ "packageName": "com.tv.app" }));
        assert_eq!(of(SourceMode::Hdmi), json!({ "inputId": "HDMI1" }));
        assert!(clean_source_config(SourceMode::App, &json!({})).is_err());
        assert_eq!(
            clean_source_config(SourceMode::Tuner, &json!({})).unwrap(),
            json!({})
        );
    }
}
