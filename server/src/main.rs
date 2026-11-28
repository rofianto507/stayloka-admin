use std::error::Error;

use stayloka_server::{
    config::{Config, required},
    db,
    http::{self, AppState},
    jobs,
    modules::platform::service,
};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "\
Pemakaian: stayloka-server [perintah]

  serve                 Jalankan API (default)
  migrate               Jalankan migrasi (memakai MIGRATION_DATABASE_URL)
  openapi               Cetak dokumen OpenAPI
  create-admin <email>  Buat super admin; kata sandi dari STAYLOKA_PASSWORD
  seed-demo <email>     Buat data contoh + owner; kata sandi dari STAYLOKA_PASSWORD
  add-subscription <propertyId> <kuotaTV> <hari>
                        Tambah langganan aktif mulai hari ini";

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    dotenvy::dotenv().ok();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    match args.as_slice() {
        [] | ["serve"] => serve().await?,
        ["migrate"] => {
            let pool = db::connect(&required("MIGRATION_DATABASE_URL")?, 1).await?;
            db::migrate(&pool).await.map_err(|e| e.to_string())?;
            println!("Migrasi selesai.");
        }
        ["openapi"] => println!("{}", http::openapi().to_pretty_json()?),
        ["create-admin", email] => {
            let password = required("STAYLOKA_PASSWORD")?;
            let pool = db::connect(&required("DATABASE_URL")?, 1).await?;
            service::create_platform_admin(&pool, email, password)
                .await
                .map_err(describe)?;
            println!("Super admin dibuat: {email}");
        }
        ["seed-demo", email] => {
            let password = required("STAYLOKA_PASSWORD")?;
            let pool = db::connect(&required("DATABASE_URL")?, 1).await?;
            let property_id = service::seed_demo(&pool, email, password)
                .await
                .map_err(describe)?;
            println!("Data contoh dibuat. Owner: {email}, propertyId: {property_id}");
        }
        ["add-subscription", property_id, quota, days] => {
            let pool = db::connect(&required("DATABASE_URL")?, 1).await?;
            service::add_subscription(&pool, property_id.parse()?, quota.parse()?, days.parse()?)
                .await
                .map_err(describe)?;
            println!("Langganan ditambahkan.");
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    Ok(())
}

/// Pesan untuk operator CLI; detail teknis ikut ditampilkan.
fn describe(error: stayloka_server::error::ApiError) -> String {
    format!("{error} ({error:?})")
}

async fn serve() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,tower_http=debug")),
        )
        .init();

    let config = Config::from_env()?;
    let pool = db::connect(&required("DATABASE_URL")?, 10).await?;
    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    jobs::spawn(pool.clone());
    tracing::info!("Stayloka API di http://{}", config.bind_addr);
    axum::serve(listener, http::app(AppState { pool, config }))
        .with_graceful_shutdown(async {
            tokio::signal::ctrl_c().await.ok();
        })
        .await?;
    Ok(())
}
