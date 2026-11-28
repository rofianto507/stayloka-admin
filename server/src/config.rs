use std::{env, path::PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    /// Satu-satunya Origin yang boleh mengubah data lewat API CMS.
    pub cms_origin: String,
    /// Folder penyimpanan gambar (pengganti object storage untuk pengembangan).
    pub media_dir: PathBuf,
    /// Awalan URL gambar yang dikirim ke TV. TV harus bisa menjangkaunya.
    pub media_base_url: String,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            bind_addr: env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into()),
            cms_origin: required("CMS_ORIGIN")?,
            media_dir: env::var("MEDIA_DIR")
                .unwrap_or_else(|_| "../data/media".into())
                .into(),
            media_base_url: env::var("MEDIA_BASE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8080/media".into()),
        })
    }
}

pub fn required(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("environment variable {name} belum diisi"))
}
