use sqlx::MySqlPool;
use uuid::Uuid;

pub struct Access {
    pub organization_id: Uuid,
    pub membership_roles: Vec<String>,
}

/// None jika properti tidak ada. `membership_roles` kosong jika pengguna bukan anggota.
pub async fn find_access(
    pool: &MySqlPool,
    user_id: Uuid,
    property_id: Uuid,
) -> Result<Option<Access>, sqlx::Error> {
    let rows: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT p.organization_id, m.role \
         FROM properties p \
         JOIN organizations o ON o.id = p.organization_id \
         LEFT JOIN memberships m \
           ON m.organization_id = p.organization_id \
          AND (m.property_id IS NULL OR m.property_id = p.id) \
          AND m.user_id = ? \
         WHERE p.id = ? \
           AND (o.status = 'active' OR EXISTS \
                (SELECT 1 FROM users u WHERE u.id = ? AND u.is_platform_admin))",
    )
    .bind(user_id)
    .bind(property_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows.first().map(|first| Access {
        organization_id: first.0,
        membership_roles: rows.iter().filter_map(|r| r.1.clone()).collect(),
    }))
}

#[derive(sqlx::FromRow)]
pub struct PropertyRow {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub organization_name: String,
    pub role: String,
}

pub async fn list_all_properties(pool: &MySqlPool) -> Result<Vec<PropertyRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT p.id, p.name, p.type AS kind, o.name AS organization_name, '' AS role \
         FROM properties p JOIN organizations o ON o.id = p.organization_id \
         ORDER BY o.name, p.name, p.id",
    )
    .fetch_all(pool)
    .await
}

pub async fn list_member_properties(
    pool: &MySqlPool,
    user_id: Uuid,
) -> Result<Vec<PropertyRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT p.id, p.name, p.type AS kind, o.name AS organization_name, m.role \
         FROM memberships m \
         JOIN organizations o ON o.id = m.organization_id AND o.status = 'active' \
         JOIN properties p \
           ON p.organization_id = m.organization_id \
          AND (m.property_id IS NULL OR m.property_id = p.id) \
         WHERE m.user_id = ? \
         ORDER BY o.name, p.name, p.id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}
