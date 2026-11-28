use serde_json::json;
use sqlx::MySqlPool;
use uuid::Uuid;

use crate::{
    audit,
    error::ApiError,
    modules::rooms::repo,
    tenancy::{Role, TenantScope},
};

fn duplicate_number(error: sqlx::Error) -> ApiError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => {
            ApiError::Conflict("Nomor kamar ini sudah dipakai.".into())
        }
        _ => ApiError::Database(error),
    }
}

fn cleaned<'a>(number: &'a str, name: &'a str) -> Result<(&'a str, &'a str), ApiError> {
    let (number, name) = (number.trim(), name.trim());
    if number.is_empty() || name.is_empty() {
        return Err(ApiError::Validation(
            "Nomor dan nama kamar belum diisi.".into(),
        ));
    }
    Ok((number, name))
}

pub async fn create(
    pool: &MySqlPool,
    scope: &TenantScope,
    number: &str,
    name: &str,
) -> Result<Uuid, ApiError> {
    scope.require(Role::Admin)?;
    let (number, name) = cleaned(number, name)?;
    let mut tx = pool.begin().await?;
    let id = repo::insert(&mut tx, scope, number, name)
        .await
        .map_err(duplicate_number)?;
    audit::insert(
        &mut tx,
        scope.audit("room.create", "room", id, Some(json!({ "number": number }))),
    )
    .await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn update(
    pool: &MySqlPool,
    scope: &TenantScope,
    room_id: Uuid,
    number: &str,
    name: &str,
) -> Result<(), ApiError> {
    scope.require(Role::Admin)?;
    let (number, name) = cleaned(number, name)?;
    let mut tx = pool.begin().await?;
    let current = repo::lock(&mut tx, scope, room_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if current.0 == number && current.1 == name {
        return Ok(());
    }
    repo::update(&mut tx, scope, room_id, number, name)
        .await
        .map_err(duplicate_number)?;
    audit::insert(
        &mut tx,
        scope.audit(
            "room.update",
            "room",
            room_id,
            Some(json!({ "number": number })),
        ),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
