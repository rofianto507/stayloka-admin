//! Job terjadwal di proses yang sama. Masa langganan dan media yatim menyusul.

use std::time::Duration;

use sqlx::MySqlPool;

use crate::modules::devices::tv_repo;

pub fn spawn(pool: MySqlPool) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            if let Err(error) = tv_repo::expire_waiting(&pool).await {
                tracing::warn!(%error, "gagal menandai kode pairing kedaluwarsa");
            }
        }
    });
}
