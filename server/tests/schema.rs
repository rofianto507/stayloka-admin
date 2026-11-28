//! Constraint database dari migrasi, diuji langsung dengan SQL. Penting karena
//! perilaku MySQL dan MariaDB tidak selalu sama.

mod common;

use common::TestApp;
use sqlx::MySqlPool;
use stayloka_server::tenancy::Role;
use uuid::Uuid;

async fn insert_membership(
    pool: &MySqlPool,
    user: Uuid,
    organization: Uuid,
    property: Option<Uuid>,
    role: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO memberships (id, user_id, organization_id, property_id, role) \
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(Uuid::now_v7())
    .bind(user)
    .bind(organization)
    .bind(property)
    .bind(role)
    .execute(pool)
    .await
    .map(|_| ())
}

#[tokio::test]
async fn membership_cannot_point_to_property_of_another_organization() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let mine = app.organization().await;
    let foreign = app.property(app.organization().await).await;
    let result = insert_membership(&app.pool, user.id, mine, Some(foreign.id), "owner").await;
    assert!(result.is_err());
}

/// FK gabungan diabaikan saat property_id NULL; FK terpisah harus menahannya.
#[tokio::test]
async fn organization_wide_membership_needs_a_real_organization() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let result = insert_membership(&app.pool, user.id, Uuid::now_v7(), None, "owner").await;
    assert!(result.is_err());
}

#[tokio::test]
async fn duplicate_memberships_are_rejected_including_organization_wide() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let organization = app.organization().await;
    let property = app.property(organization).await;

    for scope in [None, Some(property.id)] {
        insert_membership(&app.pool, user.id, organization, scope, "staff")
            .await
            .unwrap();
        let again = insert_membership(&app.pool, user.id, organization, scope, "owner").await;
        assert!(
            again
                .unwrap_err()
                .as_database_error()
                .unwrap()
                .is_unique_violation(),
            "scope {scope:?}"
        );
    }
}

#[tokio::test]
async fn check_constraints_are_enforced() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let organization = app.organization().await;
    assert!(
        insert_membership(&app.pool, user.id, organization, None, "super_admin")
            .await
            .is_err()
    );

    let property = app.property(organization).await;
    let subscription = sqlx::query(
        "INSERT INTO subscriptions (id, property_id, plan_code, tv_quota, starts_on, ends_on, status) \
         VALUES (?, ?, 'hotel', 5, '2027-01-02', '2027-01-01', 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(property.id)
    .execute(&app.pool)
    .await;
    assert!(
        subscription.is_err(),
        "ends_on sebelum starts_on harus ditolak"
    );

    let audit = sqlx::query(
        "INSERT INTO audit_logs (id, property_id, action, entity) VALUES (?, ?, 'x', 'y')",
    )
    .bind(Uuid::now_v7())
    .bind(property.id)
    .execute(&app.pool)
    .await;
    assert!(audit.is_err(), "audit properti harus punya organization_id");
}

#[tokio::test]
async fn oversized_values_fail_instead_of_being_truncated() {
    let app = TestApp::new().await;
    let result = sqlx::query("INSERT INTO organizations (id, name) VALUES (?, ?)")
        .bind(Uuid::now_v7())
        .bind("x".repeat(161))
        .execute(&app.pool)
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn timestamps_are_stored_in_utc() {
    let app = TestApp::new().await;
    let property = app.property(app.organization().await).await;
    app.member(&property, Role::Staff).await;
    let drift: i64 = sqlx::query_scalar(
        "SELECT CAST(ABS(TIMESTAMPDIFF(SECOND, created_at, UTC_TIMESTAMP(3))) AS SIGNED) \
         FROM properties WHERE id = ?",
    )
    .bind(property.id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(drift < 60, "selisih {drift} detik");
}

#[tokio::test]
async fn room_references_cannot_cross_properties() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let first = app.property(organization).await;
    let second = app.property(organization).await;
    let room = Uuid::now_v7();
    sqlx::query("INSERT INTO rooms (id, property_id, number, name) VALUES (?, ?, '1', 'a')")
        .bind(room)
        .bind(first.id)
        .execute(&app.pool)
        .await
        .unwrap();
    let stay = |property: Uuid| {
        sqlx::query(
            "INSERT INTO stays (id, property_id, room_id, checked_in_at) \
             VALUES (?, ?, ?, UTC_TIMESTAMP(3))",
        )
        .bind(Uuid::now_v7())
        .bind(property)
        .bind(room)
        .execute(&app.pool)
    };
    assert!(stay(second.id).await.is_err(), "stay lintas properti");
    stay(first.id).await.unwrap();
    assert!(
        stay(first.id).await.is_err(),
        "dua stay aktif di satu kamar"
    );

    sqlx::query("UPDATE stays SET checked_out_at = UTC_TIMESTAMP(3) WHERE room_id = ?")
        .bind(room)
        .execute(&app.pool)
        .await
        .unwrap();
    stay(first.id).await.unwrap();

    let device = sqlx::query(
        "INSERT INTO devices (id, property_id, room_id, install_id, app_version) \
         VALUES (?, ?, ?, ?, '1')",
    )
    .bind(Uuid::now_v7())
    .bind(second.id)
    .bind(room)
    .bind(Uuid::now_v7())
    .execute(&app.pool)
    .await;
    assert!(device.is_err(), "device lintas properti");
}
