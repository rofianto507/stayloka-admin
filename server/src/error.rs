use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("Silakan masuk terlebih dahulu.")]
    Unauthorized,
    #[error("Email atau kata sandi salah.")]
    InvalidCredentials,
    #[error("Anda tidak punya izin untuk tindakan ini.")]
    Forbidden,
    #[error("Permintaan ditolak karena berasal dari alamat yang tidak dikenal.")]
    ForbiddenOrigin,
    #[error("Data tidak ditemukan.")]
    NotFound,
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Conflict(String),
    #[error("TV ini sudah dicabut dari properti.")]
    DeviceRevoked,
    #[error("Kuota TV sudah penuh. Cabut TV yang tidak dipakai atau tambah kuota.")]
    QuotaExceeded,
    #[error("Properti ini tidak punya langganan yang aktif. Hubungi pengelola Stayloka.")]
    NoActiveSubscription,
    #[error("Terjadi kesalahan di server. Coba lagi sebentar lagi.")]
    Database(#[from] sqlx::Error),
    #[error("Terjadi kesalahan di server. Coba lagi sebentar lagi.")]
    Internal(String),
}

impl ApiError {
    fn parts(&self) -> (StatusCode, &'static str) {
        match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::InvalidCredentials => (StatusCode::UNAUTHORIZED, "invalid_credentials"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            Self::ForbiddenOrigin => (StatusCode::FORBIDDEN, "forbidden_origin"),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed"),
            Self::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            Self::DeviceRevoked => (StatusCode::UNAUTHORIZED, "device_revoked"),
            Self::QuotaExceeded => (StatusCode::CONFLICT, "quota_exceeded"),
            Self::NoActiveSubscription => (StatusCode::CONFLICT, "no_active_subscription"),
            Self::Database(_) | Self::Internal(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, "internal")
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match &self {
            Self::Database(e) => tracing::error!(error = %e, "kesalahan database"),
            Self::Internal(e) => tracing::error!(error = %e, "kesalahan internal"),
            _ => {}
        }
        let (status, code) = self.parts();
        let body = json!({ "error": { "code": code, "message": self.to_string() } });
        (status, Json(body)).into_response()
    }
}
