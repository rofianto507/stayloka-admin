//! Alur tahap 3: upload gambar, tema, menu, konten, publish, dan rollback.

mod common;

use axum::http::{Method, StatusCode};
use common::{MEDIA_BASE, Property, TestApp, id_of, png};
use serde_json::{Value, json};
use stayloka_server::tenancy::Role;
use uuid::Uuid;

struct Setup {
    app: TestApp,
    property: Property,
    cookie: String,
}

async fn setup() -> Setup {
    let app = TestApp::new().await;
    let property = app.property(app.organization().await).await;
    app.subscription(&property, 2, "active").await;
    let (_, _, cookie) = app.member(&property, Role::Admin).await;
    Setup {
        app,
        property,
        cookie,
    }
}

impl Setup {
    async fn send(&self, method: Method, suffix: &str, body: Option<Value>) -> common::Response {
        let path = format!("/api/v1/properties/{}{suffix}", self.property.id);
        self.app
            .request(method, path, Some(&self.cookie), body)
            .await
    }

    async fn create(&self, suffix: &str, body: Value) -> Uuid {
        let response = self.send(Method::POST, suffix, Some(body)).await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        id_of(&response.body["id"])
    }
}

fn menu(label: &str, enabled: bool) -> Value {
    json!({ "type": "info", "label": { "id": label, "en": "" }, "sortOrder": 1, "enabled": enabled })
}

fn page(menu_id: Option<Uuid>, title: &str, media_id: Option<Uuid>, enabled: bool) -> Value {
    json!({
        "menuId": menu_id, "type": "page", "title": { "id": title, "en": title },
        "body": { "text": { "id": "Isi", "en": "Body" }, "liar": "dibuang" },
        "mediaId": media_id, "startsAt": null, "endsAt": null, "sortOrder": 1, "enabled": enabled
    })
}

#[tokio::test]
async fn published_content_reaches_the_tv_and_can_be_rolled_back() {
    let s = setup().await;
    let room = s.app.room(&s.property, &s.cookie).await;
    let tv = s.app.paired_device(&s.property, &s.cookie, room).await;
    let image = png(64, 32);
    let logo = s.app.upload_image(&s.property, &s.cookie, &image).await;

    let theme = s
        .send(
            Method::PUT,
            "/theme",
            Some(json!({
                "layoutTemplate": "villa",
                "colors": { "primary": "#17224d", "accent": "#FF6B4A", "background": "#F4F5FA" },
                "logoMediaId": logo, "backgroundMediaId": null
            })),
        )
        .await;
    assert_eq!(theme.status, StatusCode::NO_CONTENT, "{}", theme.body);

    let shown = s.create("/menus", menu("Informasi", true)).await;
    let hidden = s.create("/menus", menu("Tersembunyi", false)).await;
    s.create("/contents", page(Some(shown), "Tampil", Some(logo), true))
        .await;
    s.create("/contents", page(Some(shown), "Nonaktif", None, false))
        .await;
    s.create("/contents", page(Some(hidden), "Menu mati", None, true))
        .await;
    let first = s.send(Method::POST, "/publish", None).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);

    let config = s.app.tv_get(&tv, "/tv/v1/config").await.body;
    assert_eq!(config["theme"]["layoutTemplate"], "villa");
    assert_eq!(config["theme"]["colors"]["primary"], "#17224D");
    assert!(config["theme"]["background"].is_null());
    let media = &config["theme"]["logo"];
    let url = media["url"].as_str().unwrap();
    assert!(
        url.starts_with(MEDIA_BASE) && url.ends_with(".png"),
        "{url}"
    );
    assert_eq!(
        (media["width"].as_u64(), media["height"].as_u64()),
        (Some(64), Some(32))
    );
    assert_eq!(media["sizeBytes"], image.len());
    assert_eq!(media["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(config["menus"].as_array().unwrap().len(), 1);
    // Bahasa Inggris kosong diisi teks Indonesia.
    assert_eq!(
        config["menus"][0]["label"],
        json!({ "id": "Informasi", "en": "Informasi" })
    );
    assert_eq!(config["contents"].as_array().unwrap().len(), 1);
    assert_eq!(config["contents"][0]["title"]["id"], "Tampil");
    assert_eq!(
        config["contents"][0]["body"],
        json!({ "text": { "id": "Isi", "en": "Body" } })
    );

    // Gambar bisa diunduh tanpa token.
    let path = format!("/media{}", url.strip_prefix(MEDIA_BASE).unwrap());
    let download = s.app.tv(Method::GET, &path, &[], None).await;
    assert_eq!(download.status, StatusCode::OK);

    s.create("/contents", page(None, "Baru", None, true)).await;
    assert_eq!(
        s.send(Method::POST, "/publish", None).await.status,
        StatusCode::CREATED
    );
    let second = s.app.tv_get(&tv, "/tv/v1/config").await.body;
    assert_eq!(second["contents"].as_array().unwrap().len(), 2);

    let rollback = s
        .send(Method::POST, "/publish-versions/1/republish", None)
        .await;
    assert_eq!(rollback.status, StatusCode::CREATED, "{}", rollback.body);
    assert_eq!(rollback.body["versionNo"], 3);
    let third = s.app.tv_get(&tv, "/tv/v1/config").await.body;
    assert_eq!(third["publishNo"], 3);
    assert_eq!(third["contents"], config["contents"]);
    assert_eq!(third["theme"], config["theme"]);

    // Draft tidak ikut mundur, jadi tercatat ada perubahan belum terbit.
    let status = s.send(Method::GET, "/publish-versions", None).await.body;
    assert_eq!(status["hasUnpublishedChanges"], true);
    let linked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM publish_media m JOIN publish_versions v ON v.id = m.publish_id \
         WHERE v.property_id = ?",
    )
    .bind(s.property.id)
    .fetch_one(&s.app.pool)
    .await
    .unwrap();
    assert_eq!(
        linked, 3,
        "tiap versi mencatat medianya, termasuk hasil rollback"
    );

    let missing = s
        .send(Method::POST, "/publish-versions/99/republish", None)
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn uploads_are_verified_and_cannot_be_overwritten() {
    let s = setup().await;
    let start = |mime: &str, size: usize| {
        s.send(
            Method::POST,
            "/media/uploads",
            Some(json!({ "mime": mime, "sizeBytes": size })),
        )
    };
    for (mime, size) in [
        ("image/svg+xml", 10),
        ("image/png", 0),
        ("image/png", 5 * 1024 * 1024 + 1),
    ] {
        assert_eq!(
            start(mime, size).await.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{mime} {size}"
        );
    }

    // Isi file diperiksa, bukan hanya jenis yang diakui.
    let fake = b"<html><script>alert(1)</script></html>".to_vec();
    let ticket = start("image/png", fake.len()).await.body;
    let url = ticket["uploadUrl"].as_str().unwrap();
    assert_eq!(
        s.app.put_bytes(url, fake).await.status,
        StatusCode::NO_CONTENT
    );
    let complete = format!("/media/{}/complete", id_of(&ticket["mediaId"]));
    let rejected = s.send(Method::POST, &complete, None).await;
    assert_eq!(
        rejected.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        rejected.body
    );

    let image = png(10, 10);
    let ticket = start("image/png", image.len()).await.body;
    let url = ticket["uploadUrl"].as_str().unwrap().to_owned();
    let media_id = id_of(&ticket["mediaId"]);
    let wrong_token = format!("/uploads/{media_id}?token=salah");
    assert_eq!(
        s.app.put_bytes(&wrong_token, image.clone()).await.status,
        StatusCode::NOT_FOUND
    );
    let short = s.app.put_bytes(&url, image[..8].to_vec()).await;
    assert_eq!(short.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Belum selesai diunggah: tidak bisa dipakai.
    let early = s
        .create_attempt(page(None, "Dini", Some(media_id), true))
        .await;
    assert_eq!(early.status, StatusCode::UNPROCESSABLE_ENTITY);

    assert_eq!(
        s.app.put_bytes(&url, image.clone()).await.status,
        StatusCode::NO_CONTENT
    );
    let complete = format!("/media/{media_id}/complete");
    for _ in 0..2 {
        let done = s.send(Method::POST, &complete, None).await;
        assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    }
    // Token tidak berlaku lagi sesudah gambar diperiksa.
    assert_eq!(
        s.app.put_bytes(&url, image).await.status,
        StatusCode::NOT_FOUND
    );

    let traversal = s
        .app
        .tv(Method::GET, "/media/..%2F..%2Fserver/.env", &[], None)
        .await;
    assert_eq!(traversal.status, StatusCode::NOT_FOUND);
}

impl Setup {
    async fn create_attempt(&self, body: Value) -> common::Response {
        self.send(Method::POST, "/contents", Some(body)).await
    }
}

#[tokio::test]
async fn drafts_are_validated() {
    let s = setup().await;
    let menu_id = s.create("/menus", menu("Info", true)).await;
    let mut content = page(Some(menu_id), "A", None, true);
    for (kind, body) in [
        ("wifi", json!({ "ssid": "" , "password": "x" })),
        ("app_shortcut", json!({ "packageName": "bukan paket" })),
        ("contact", json!({})),
        ("promo", json!({ "text": { "id": "  " } })),
    ] {
        content["type"] = json!(kind);
        content["body"] = body;
        let response = s.create_attempt(content.clone()).await;
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{kind}: {}",
            response.body
        );
    }

    let mut schedule = page(None, "Jadwal", None, true);
    schedule["startsAt"] = json!("2027-01-02T00:00:00Z");
    schedule["endsAt"] = json!("2027-01-01T00:00:00Z");
    assert_eq!(
        s.create_attempt(schedule).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let colors = json!({
        "layoutTemplate": "hotel",
        "colors": { "primary": "merah", "accent": "#FF6B4A", "background": "#F4F5FA" },
        "logoMediaId": null, "backgroundMediaId": null
    });
    let theme = s.send(Method::PUT, "/theme", Some(colors)).await;
    assert_eq!(
        theme.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        theme.body
    );

    s.create("/contents", page(Some(menu_id), "Isi", None, true))
        .await;
    let delete = s
        .send(Method::DELETE, &format!("/menus/{menu_id}"), None)
        .await;
    assert_eq!(delete.status, StatusCode::CONFLICT, "{}", delete.body);
}
