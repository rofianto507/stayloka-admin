//! Tahap 4: kanal, impor M3U, sumber TV, dan penugasan tiga tingkat.

mod common;

use axum::http::{Method, StatusCode};
use common::{Property, Response, TestApp, Tv, id_of};
use serde_json::{Value, json};
use stayloka_server::tenancy::Role;
use uuid::Uuid;

struct Setup {
    app: TestApp,
    property: Property,
    cookie: String,
    room: Uuid,
}

async fn setup() -> Setup {
    let app = TestApp::new().await;
    let property = app.property(app.organization().await).await;
    app.subscription(&property, 5, "active").await;
    let (_, _, cookie) = app.member(&property, Role::Admin).await;
    let room = app.room(&property, &cookie).await;
    Setup {
        app,
        property,
        cookie,
        room,
    }
}

impl Setup {
    async fn send(&self, method: Method, suffix: &str, body: Option<Value>) -> Response {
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

    async fn source(&self, mode: &str, label: &str, config: Value) -> Uuid {
        self.create(
            "/tv-sources",
            json!({ "mode": mode, "label": label, "config": config, "enabled": true }),
        )
        .await
    }

    async fn assign(
        &self,
        scope: &str,
        profile: Option<Uuid>,
        room: Option<Uuid>,
        ids: &[Uuid],
    ) -> Response {
        self.send(
            Method::PUT,
            "/tv-source-assignments",
            Some(json!({
                "scope": scope, "deviceProfileId": profile, "roomId": room, "tvSourceIds": ids
            })),
        )
        .await
    }

    async fn publish(&self) {
        let response = self.send(Method::POST, "/publish", None).await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
    }

    async fn config(&self, tv: &Tv) -> Value {
        self.app.tv_get(tv, "/tv/v1/config").await.body
    }

    async fn live(&self, tv: &Tv) -> Value {
        self.app.tv_get(tv, "/tv/v1/live").await.body
    }

    async fn room_rev(&self, tv: &Tv) -> u64 {
        self.app.heartbeat(tv, json!([])).await.body["roomRev"]
            .as_u64()
            .unwrap()
    }

    async fn profile_id(&self) -> Uuid {
        let profiles = self.send(Method::GET, "/device-profiles", None).await.body;
        id_of(&profiles[0]["id"])
    }
}

fn labels(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|s| s["label"].as_str().unwrap())
        .collect()
}

/// Syarat selesai tahap 4: penugasan properti, model TV, dan kamar bekerja.
#[tokio::test]
async fn source_assignments_work_at_three_levels() {
    let s = setup().await;
    let tv = s.app.paired_device(&s.property, &s.cookie, s.room).await;
    let antenna = s.source("TUNER", "Antena", json!({})).await;
    let iptv = s.source("IPTV", "TV Hotel", json!({ "liar": 1 })).await;
    let hdmi = s
        .source("HDMI", "Decoder", json!({ "inputId": "HDMI1" }))
        .await;

    // Tingkat properti: draft, baru sampai ke TV setelah publish.
    assert_eq!(
        s.assign("property", None, None, &[iptv, antenna])
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(s.config(&tv).await["tvSources"], json!([]));
    s.publish().await;
    let config = s.config(&tv).await;
    assert_eq!(labels(&config["tvSources"]), ["TV Hotel", "Antena"]);
    assert_eq!(
        config["tvSources"][0],
        json!({
            "id": iptv, "mode": "IPTV", "label": "TV Hotel", "config": {}, "sortOrder": 1
        })
    );
    assert_eq!(config["tvSources"][1]["sortOrder"], 2);
    // Data internal server tidak dikirim ke TV.
    assert!(config.get("profileTvSources").is_none() && config.get("sourceCatalog").is_none());

    // Tingkat model TV menggantikan default.
    let profile = s.profile_id().await;
    assert_eq!(
        s.assign("profile", Some(profile), None, &[antenna])
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    s.publish().await;
    assert_eq!(labels(&s.config(&tv).await["tvSources"]), ["Antena"]);
    assert!(s.live(&tv).await["roomTvSources"].is_null());

    // Tingkat kamar: langsung berlaku tanpa publish.
    let before = s.room_rev(&tv).await;
    assert_eq!(
        s.assign("room", None, Some(s.room), &[hdmi]).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(s.room_rev(&tv).await, before + 1);
    let live = s.live(&tv).await;
    assert_eq!(
        live["roomTvSources"],
        json!([{
            "id": hdmi, "mode": "HDMI", "label": "Decoder",
            "config": { "inputId": "HDMI1" }, "sortOrder": 1
        }])
    );
    // Daftar yang sama tidak menaikkan revisi lagi.
    s.assign("room", None, Some(s.room), &[hdmi]).await;
    assert_eq!(s.room_rev(&tv).await, before + 1);

    // Mengosongkan penugasan kamar mengembalikan daftar dari /config.
    assert_eq!(
        s.assign("room", None, Some(s.room), &[]).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(s.room_rev(&tv).await, before + 2);
    assert!(s.live(&tv).await["roomTvSources"].is_null());
}

/// Penugasan kamar berlaku langsung, tetapi definisi sumbernya tetap draft.
#[tokio::test]
async fn room_override_never_exposes_unpublished_source_definitions() {
    let s = setup().await;
    let tv = s.app.paired_device(&s.property, &s.cookie, s.room).await;
    s.publish().await;
    let source = s
        .source("APP", "Aplikasi", json!({ "packageName": "com.satu.tv" }))
        .await;
    s.assign("room", None, Some(s.room), &[source]).await;
    assert!(s.live(&tv).await["roomTvSources"].is_null(), "belum terbit");

    // Publish menaikkan revisi kamar agar TV mengambil ulang /live.
    let before = s.room_rev(&tv).await;
    s.publish().await;
    assert_eq!(s.room_rev(&tv).await, before + 1);
    assert_eq!(
        s.live(&tv).await["roomTvSources"][0]["config"]["packageName"],
        "com.satu.tv"
    );

    let edit = s
        .send(
            Method::PUT,
            &format!("/tv-sources/{source}"),
            Some(json!({
                "mode": "APP", "label": "Diubah",
                "config": { "packageName": "com.dua.tv" }, "enabled": true
            })),
        )
        .await;
    assert_eq!(edit.status, StatusCode::NO_CONTENT, "{}", edit.body);
    assert_eq!(s.live(&tv).await["roomTvSources"][0]["label"], "Aplikasi");

    // Rollback ke versi tanpa sumber itu: daftar kamar tidak bisa dipakai.
    let rollback = s
        .send(Method::POST, "/publish-versions/1/republish", None)
        .await;
    assert_eq!(rollback.status, StatusCode::CREATED);
    assert_eq!(s.room_rev(&tv).await, before + 2);
    assert!(s.live(&tv).await["roomTvSources"].is_null());
}

#[tokio::test]
async fn channels_follow_publish_and_disabled_items_are_hidden() {
    let s = setup().await;
    let tv = s.app.paired_device(&s.property, &s.cookie, s.room).await;
    let category = s
        .create(
            "/channel-categories",
            json!({ "name": "Nasional", "sortOrder": 1 }),
        )
        .await;
    let channel = |number: u32, name: &str, enabled: bool| {
        json!({
            "categoryId": category, "number": number, "name": name, "logoMediaId": null,
            "streamUrl": "udp://@239.0.0.1:1234", "protocol": "udp", "enabled": enabled
        })
    };
    s.create("/channels", channel(2, "Dua", true)).await;
    s.create("/channels", channel(1, "Satu", true)).await;
    s.create("/channels", channel(3, "Mati", false)).await;

    let duplicate = s
        .send(Method::POST, "/channels", Some(channel(1, "Kembar", true)))
        .await;
    assert_eq!(duplicate.status, StatusCode::CONFLICT, "{}", duplicate.body);
    let mut unsafe_url = channel(9, "Jahat", true);
    unsafe_url["streamUrl"] = json!("file:///etc/passwd");
    let rejected = s.send(Method::POST, "/channels", Some(unsafe_url)).await;
    assert_eq!(rejected.status, StatusCode::UNPROCESSABLE_ENTITY);
    let delete = s
        .send(
            Method::DELETE,
            &format!("/channel-categories/{category}"),
            None,
        )
        .await;
    assert_eq!(delete.status, StatusCode::CONFLICT);

    assert_eq!(s.config(&tv).await["channels"], json!([]));
    s.publish().await;
    let config = s.config(&tv).await;
    assert_eq!(config["channelCategories"][0]["name"], "Nasional");
    let channels = config["channels"].as_array().unwrap();
    assert_eq!(channels.len(), 2);
    assert_eq!(channels[0]["name"], "Satu");
    assert_eq!(channels[0]["categoryId"], json!(category));
    assert_eq!(channels[0]["streamUrl"], "udp://@239.0.0.1:1234");
    assert!(channels[0]["logo"].is_null());
}

#[tokio::test]
async fn m3u_import_is_repeatable_and_reports_skipped_lines() {
    let s = setup().await;
    let file = "#EXTM3U\n\
        #EXTINF:-1 tvg-chno=\"5\" group-title=\"Berita\",Berita Satu\n\
        udp://@239.1.1.1:1000\n\
        #EXTINF:-1 tvg-chno=\"5\" group-title=\"berita\",Nomor Bentrok\n\
        https://tv.test/a.m3u8\n\
        #EXTINF:-1,Tidak Didukung\n\
        rtmp://tv.test/b\n";
    let import = || {
        s.send(
            Method::POST,
            "/channels/import",
            Some(json!({ "content": file })),
        )
    };

    let first = import().await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(first.body["imported"], 2);
    assert_eq!(first.body["skipped"].as_array().unwrap().len(), 1);
    let channels = s.send(Method::GET, "/channels", None).await.body;
    let numbers: Vec<u64> = channels
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["number"].as_u64().unwrap())
        .collect();
    assert_eq!(numbers, [1, 5]);
    let categories = s.send(Method::GET, "/channel-categories", None).await.body;
    assert_eq!(
        categories.as_array().unwrap().len(),
        1,
        "nama grup tidak peka huruf besar"
    );

    let again = import().await;
    assert_eq!(again.body["imported"], 0);
    assert_eq!(again.body["skipped"].as_array().unwrap().len(), 3);

    let empty = s
        .send(
            Method::POST,
            "/channels/import",
            Some(json!({ "content": "#EXTM3U" })),
        )
        .await;
    assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn assignment_targets_and_source_deletion_are_validated() {
    let s = setup().await;
    let source = s.source("IPTV", "TV", json!({})).await;
    for response in [
        // Cakupan tidak cocok dengan ID yang dikirim.
        s.assign("property", None, Some(s.room), &[source]).await,
        s.assign("room", None, None, &[source]).await,
        s.assign("property", None, None, &[source, source]).await,
    ] {
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            response.body
        );
    }
    // Model TV yang tidak dipakai properti ini dianggap tidak ada.
    let other = setup().await;
    other
        .app
        .paired_device(&other.property, &other.cookie, other.room)
        .await;
    let foreign_profile = other.profile_id().await;
    let response = s
        .assign("profile", Some(foreign_profile), None, &[source])
        .await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);

    s.assign("room", None, Some(s.room), &[source]).await;
    let path = format!("/tv-sources/{source}");
    assert_eq!(
        s.send(Method::DELETE, &path, None).await.status,
        StatusCode::CONFLICT
    );
    s.assign("room", None, Some(s.room), &[]).await;
    assert_eq!(
        s.send(Method::DELETE, &path, None).await.status,
        StatusCode::NO_CONTENT
    );

    let bad = s
        .send(
            Method::POST,
            "/tv-sources",
            Some(json!({ "mode": "APP", "label": "x", "config": {}, "enabled": true })),
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn database_rejects_scope_that_does_not_match_its_ids() {
    let s = setup().await;
    let source = s.source("IPTV", "TV", json!({})).await;
    for (scope, room) in [
        ("property", Some(s.room)),
        ("room", None),
        ("profile", None),
    ] {
        let result = sqlx::query(
            "INSERT INTO tv_source_assignments (id, property_id, tv_source_id, scope, room_id) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(Uuid::now_v7())
        .bind(s.property.id)
        .bind(source)
        .bind(scope)
        .bind(room)
        .execute(&s.app.pool)
        .await;
        assert!(result.is_err(), "{scope} {room:?}");
    }
}
