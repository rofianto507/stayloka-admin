use sqlx::{MySqlConnection, MySqlPool};
use uuid::Uuid;

use crate::tenancy::{Role, TenantScope};

// ---------------------------------------------------------------------------
// Data properti: selalu lewat TenantScope.
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
pub struct Property {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub timezone: String,
}

#[derive(sqlx::FromRow)]
pub struct Member {
    pub membership_id: Uuid,
    pub email: String,
    pub role: String,
    pub organization_wide: bool,
}

pub async fn get_property(
    pool: &MySqlPool,
    scope: &TenantScope,
) -> Result<Option<Property>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, type AS kind, timezone FROM properties WHERE id = ?")
        .bind(scope.property_id())
        .fetch_optional(pool)
        .await
}

pub async fn rename_property(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE properties SET name = ? WHERE id = ?")
        .bind(name)
        .bind(scope.property_id())
        .execute(conn)
        .await?;
    Ok(())
}

/// Anggota properti, termasuk yang aksesnya berlaku untuk seluruh organisasi.
pub async fn list_members(
    pool: &MySqlPool,
    scope: &TenantScope,
) -> Result<Vec<Member>, sqlx::Error> {
    sqlx::query_as(
        "SELECT m.id AS membership_id, u.email, m.role, \
                (m.property_id IS NULL) AS organization_wide \
         FROM memberships m JOIN users u ON u.id = m.user_id \
         WHERE m.organization_id = ? AND (m.property_id = ? OR m.property_id IS NULL) \
         ORDER BY u.email, m.id",
    )
    .bind(scope.organization_id())
    .bind(scope.property_id())
    .fetch_all(pool)
    .await
}

pub async fn add_member(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    user_id: Uuid,
    role: Role,
) -> Result<Uuid, sqlx::Error> {
    insert_membership(
        conn,
        user_id,
        scope.organization_id(),
        Some(scope.property_id()),
        role,
    )
    .await
}

/// Hanya membership tingkat properti ini. Akses tingkat organisasi tidak tersentuh.
pub async fn find_property_member_user(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    membership_id: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT user_id FROM memberships WHERE id = ? AND property_id = ? FOR UPDATE",
    )
    .bind(membership_id)
    .bind(scope.property_id())
    .fetch_optional(conn)
    .await
}

pub async fn delete_property_member(
    conn: &mut MySqlConnection,
    scope: &TenantScope,
    membership_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM memberships WHERE id = ? AND property_id = ?")
        .bind(membership_id)
        .bind(scope.property_id())
        .execute(conn)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Provisioning: tingkat platform (CLI, nanti super admin). Tidak memakai
// TenantScope, jadi jangan dipanggil dari route `/properties/{property_id}`.
// ---------------------------------------------------------------------------

pub async fn insert_organization(
    conn: &mut MySqlConnection,
    name: &str,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO organizations (id, name) VALUES (?, ?)")
        .bind(id)
        .bind(name)
        .execute(conn)
        .await?;
    Ok(id)
}

pub async fn insert_property(
    conn: &mut MySqlConnection,
    organization_id: Uuid,
    name: &str,
    kind: &str,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO properties (id, organization_id, name, type) VALUES (?, ?, ?, ?)")
        .bind(id)
        .bind(organization_id)
        .bind(name)
        .bind(kind)
        .execute(conn)
        .await?;
    Ok(id)
}

pub async fn insert_membership(
    conn: &mut MySqlConnection,
    user_id: Uuid,
    organization_id: Uuid,
    property_id: Option<Uuid>,
    role: Role,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO memberships (id, user_id, organization_id, property_id, role) \
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(user_id)
    .bind(organization_id)
    .bind(property_id)
    .bind(role.as_str())
    .execute(conn)
    .await?;
    Ok(id)
}

/// Langganan yang dimulai hari ini (tanggal UTC) selama `days` hari.
pub async fn insert_subscription(
    conn: &mut MySqlConnection,
    property_id: Uuid,
    plan_code: &str,
    tv_quota: u32,
    days: u32,
    status: &str,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO subscriptions          (id, property_id, plan_code, tv_quota, starts_on, ends_on, status)          VALUES (?, ?, ?, ?, UTC_DATE(), UTC_DATE() + INTERVAL ? DAY, ?)",
    )
    .bind(id)
    .bind(property_id)
    .bind(plan_code)
    .bind(tv_quota)
    .bind(days)
    .bind(status)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn find_user_id(
    conn: &mut MySqlConnection,
    email: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
        .bind(email)
        .fetch_optional(conn)
        .await
}
