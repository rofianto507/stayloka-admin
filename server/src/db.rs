use sqlx::{Executor, MySqlPool, mysql::MySqlPoolOptions};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn connect(url: &str, max_connections: u32) -> Result<MySqlPool, sqlx::Error> {
    MySqlPoolOptions::new()
        .max_connections(max_connections)
        .after_connect(|conn, _| {
            Box::pin(async move {
                // Sebagian instalasi (mis. XAMPP) mematikan strict mode, sehingga data
                // yang tidak valid dipotong diam-diam. Nyalakan untuk sesi ini saja.
                conn.execute("SET SESSION sql_mode = CONCAT(@@sql_mode, ',STRICT_ALL_TABLES')")
                    .await?;
                // REPEATABLE READ memasang gap lock yang bisa membuat transaksi antar
                // properti saling deadlock. Urutan antar transaksi dijaga dengan
                // mengunci baris induk (properti, langganan, pairing).
                conn.execute("SET SESSION TRANSACTION ISOLATION LEVEL READ COMMITTED")
                    .await?;
                Ok(())
            })
        })
        .connect(url)
        .await
}

/// Menjalankan migrasi secara bergantian antar proses.
///
/// Kunci bawaan sqlx memakai `GET_LOCK(.., -1)`. MariaDB menolak timeout negatif
/// dan tidak mengunci apa pun, jadi kunci sendiri dipasang di sini.
pub async fn migrate(pool: &MySqlPool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    const LOCK: &str = "CONCAT('stayloka_migrate:', DATABASE())";
    let mut conn = pool.acquire().await?;
    // Koneksi tidak dikembalikan ke pool, agar kunci pasti lepas walau migrasi gagal.
    conn.close_on_drop();
    let locked: Option<i64> =
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT GET_LOCK({LOCK}, 60)")))
            .fetch_one(&mut *conn)
            .await?;
    if locked != Some(1) {
        return Err("gagal mengunci database untuk migrasi".into());
    }
    MIGRATOR.run(&mut *conn).await?;
    Ok(())
}
