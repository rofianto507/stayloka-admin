mod common;

use axum::http::{Method, StatusCode};
use common::{PASSWORD, TestApp, unique_email};
use serde_json::json;
use stayloka_server::tenancy::Role;

#[tokio::test]
async fn login_sets_hardened_cookie_and_stores_only_the_hash() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let response = app
        .request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            // Email tidak peka huruf besar dan spasi di tepi diabaikan.
            Some(json!({ "email": format!("  {}  ", user.email.to_uppercase()), "password": PASSWORD })),
        )
        .await;
    assert_eq!(response.status, StatusCode::NO_CONTENT, "{}", response.body);
    let cookie = response.set_cookie.unwrap();
    for flag in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/", "Max-Age="] {
        assert!(cookie.contains(flag), "{flag} tidak ada di {cookie}");
    }
    let token = cookie.split(';').next().unwrap().split_once('=').unwrap().1;
    assert_eq!(token.len(), 64);
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT token_hash FROM user_sessions WHERE user_id = ?")
            .bind(user.id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(stored, stayloka_server::auth::service::token_hash(token));
}

#[tokio::test]
async fn wrong_password_and_unknown_email_look_the_same() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let mut bodies = Vec::new();
    for (email, password) in [
        (user.email.clone(), "salah-sama-sekali"),
        (unique_email("tidak-ada"), PASSWORD),
    ] {
        let response = app
            .request(
                Method::POST,
                "/api/v1/auth/login",
                None,
                Some(json!({ "email": email, "password": password })),
            )
            .await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED);
        assert!(response.set_cookie.is_none());
        bodies.push(response.body);
    }
    assert_eq!(bodies[0], bodies[1]);
}

#[tokio::test]
async fn disabled_user_cannot_login_and_loses_existing_session() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let cookie = app.login(&user).await;
    sqlx::query("UPDATE users SET status = 'disabled' WHERE id = ?")
        .bind(user.id)
        .execute(&app.pool)
        .await
        .unwrap();

    let me = app
        .request(Method::GET, "/api/v1/me", Some(&cookie), None)
        .await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
    let login = app
        .request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": user.email, "password": PASSWORD })),
        )
        .await;
    assert_eq!(login.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_revokes_the_session_on_the_server() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let cookie = app.login(&user).await;
    let logout = app
        .request(Method::POST, "/api/v1/auth/logout", Some(&cookie), None)
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);
    // Cookie lama yang disalin tetap tidak berlaku.
    let me = app
        .request(Method::GET, "/api/v1/me", Some(&cookie), None)
        .await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn expired_session_is_rejected() {
    let app = TestApp::new().await;
    let user = app.user(false).await;
    let cookie = app.login(&user).await;
    sqlx::query(
        "UPDATE user_sessions SET expires_at = UTC_TIMESTAMP(3) - INTERVAL 1 SECOND WHERE user_id = ?",
    )
    .bind(user.id)
    .execute(&app.pool)
    .await
    .unwrap();
    let me = app
        .request(Method::GET, "/api/v1/me", Some(&cookie), None)
        .await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn me_lists_each_property_once_with_the_highest_role() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let first = app.property(organization).await;
    let second = app.property(organization).await;
    let _foreign = app.property(app.organization().await).await;
    let user = app.user(false).await;
    app.membership(&user, organization, None, Role::Staff).await;
    app.membership(&user, organization, Some(first.id), Role::Owner)
        .await;
    let cookie = app.login(&user).await;

    let me = app
        .request(Method::GET, "/api/v1/me", Some(&cookie), None)
        .await;
    assert_eq!(me.status, StatusCode::OK);
    let properties = me.body["properties"].as_array().unwrap();
    assert_eq!(properties.len(), 2);
    let role_of = |id: uuid::Uuid| {
        properties
            .iter()
            .find(|p| p["id"] == id.to_string())
            .map(|p| p["role"].as_str().unwrap().to_owned())
    };
    assert_eq!(role_of(first.id).as_deref(), Some("owner"));
    assert_eq!(role_of(second.id).as_deref(), Some("staff"));
}

#[tokio::test]
async fn adding_an_existing_account_never_changes_its_password() {
    let app = TestApp::new().await;
    let property = app.property(app.organization().await).await;
    let (_, _, owner) = app.member(&property, Role::Owner).await;
    let existing = app.user(false).await;
    let body =
        json!({ "email": existing.email, "password": "kata-sandi-lain-999", "role": "admin" });
    let path = format!("/api/v1/properties/{}/users", property.id);

    let added = app
        .request(Method::POST, &path, Some(&owner), Some(body.clone()))
        .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.body);
    app.login(&existing).await; // kata sandi lama masih berlaku

    let again = app
        .request(Method::POST, &path, Some(&owner), Some(body))
        .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn super_admin_role_cannot_be_granted_and_input_is_validated() {
    let app = TestApp::new().await;
    let property = app.property(app.organization().await).await;
    let (_, own_membership, owner) = app.member(&property, Role::Owner).await;
    let path = format!("/api/v1/properties/{}/users", property.id);

    for body in [
        json!({ "email": unique_email("a"), "password": PASSWORD, "role": "super_admin" }),
        json!({ "email": unique_email("b"), "password": "pendek", "role": "staff" }),
        json!({ "email": "bukan-email", "password": PASSWORD, "role": "staff" }),
        json!({ "role": "staff" }),
    ] {
        let response = app
            .request(Method::POST, &path, Some(&owner), Some(body))
            .await;
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            response.body
        );
        assert_eq!(response.body["error"]["code"], "validation_failed");
    }

    // Nama yang melebihi kolom ditolak, bukan dipotong.
    let rename = app
        .request(
            Method::PATCH,
            format!("/api/v1/properties/{}", property.id),
            Some(&owner),
            Some(json!({ "name": "x".repeat(161) })),
        )
        .await;
    assert_eq!(rename.status, StatusCode::UNPROCESSABLE_ENTITY);

    let remove_self = app
        .request(
            Method::DELETE,
            format!("{path}/{own_membership}"),
            Some(&owner),
            None,
        )
        .await;
    assert_eq!(remove_self.status, StatusCode::CONFLICT);
}
