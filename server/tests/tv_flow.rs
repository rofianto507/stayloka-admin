//! Alur tahap 2: kamar, pairing, token, heartbeat, config, publish.

mod common;

use axum::http::{Method, StatusCode};
use common::{Property, TestApp, Tv};
use serde_json::{Value, json};
use stayloka_server::tenancy::Role;
use uuid::Uuid;

struct Setup {
    app: TestApp,
    property: Property,
    cookie: String,
    room: Uuid,
}

async fn setup(tv_quota: u32) -> Setup {
    let app = TestApp::new().await;
    let property = app.property(app.organization().await).await;
    app.subscription(&property, tv_quota, "active").await;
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
    fn path(&self, suffix: &str) -> String {
        format!("/api/v1/properties/{}{suffix}", self.property.id)
    }

    async fn pair(&self) -> Tv {
        self.app
            .paired_device(&self.property, &self.cookie, self.room)
            .await
    }

    async fn publish(&self) -> u64 {
        let response = self
            .app
            .request(
                Method::POST,
                self.path("/publish"),
                Some(&self.cookie),
                None,
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        response.body["versionNo"].as_u64().unwrap()
    }

    async fn get(&self, suffix: &str) -> Value {
        let response = self
            .app
            .request(Method::GET, self.path(suffix), Some(&self.cookie), None)
            .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        response.body
    }

    async fn rename_property(&self, name: &str) {
        let response = self
            .app
            .request(
                Method::PATCH,
                self.path(""),
                Some(&self.cookie),
                Some(json!({ "name": name })),
            )
            .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    }
}

/// Syarat selesai tahap 2: TV tersambung dan nama hotel berubah setelah publish.
#[tokio::test]
async fn hotel_name_reaches_the_tv_only_after_publish() {
    let s = setup(2).await;
    let tv = s.pair().await;

    let before = s.app.tv_get(&tv, "/tv/v1/config").await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.body);
    assert_eq!(before.body["publishNo"], 0);
    assert_eq!(before.body["schemaVersion"], 1);
    assert!(before.body["theme"].is_null() && before.body["technicianPin"].is_null());
    for list in [
        "menus",
        "contents",
        "channelCategories",
        "channels",
        "tvSources",
    ] {
        assert_eq!(before.body[list], json!([]), "{list}");
    }

    s.rename_property("Hotel Satu").await;
    assert_eq!(s.publish().await, 1);
    let first = s.app.tv_get(&tv, "/tv/v1/config").await;
    assert_eq!(first.body["property"]["name"], "Hotel Satu");

    // Perubahan draft tidak sampai ke TV.
    s.rename_property("Hotel Dua").await;
    let draft = s.app.tv_get(&tv, "/tv/v1/config").await;
    assert_eq!(draft.body, first.body);
    assert_eq!(
        s.get("/publish-versions").await["hasUnpublishedChanges"],
        true
    );

    assert_eq!(s.publish().await, 2);
    assert_eq!(s.app.heartbeat(&tv, json!([])).await.body["publishNo"], 2);
    let second = s.app.tv_get(&tv, "/tv/v1/config").await;
    assert_eq!(second.body["property"]["name"], "Hotel Dua");
    assert_ne!(second.etag, first.etag);

    let status = s.get("/publish-versions").await;
    assert_eq!(status["currentPublishNo"], 2);
    assert_eq!(status["hasUnpublishedChanges"], false);
    assert_eq!(status["versions"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn config_supports_etag() {
    let s = setup(1).await;
    let tv = s.pair().await;
    s.publish().await;
    let first = s.app.tv_get(&tv, "/tv/v1/config").await;
    let etag = first.etag.expect("ETag");
    let bearer = format!("Bearer {}", tv.token);
    let cached = s
        .app
        .tv(
            Method::GET,
            "/tv/v1/config",
            &[("authorization", &bearer), ("if-none-match", &etag)],
            None,
        )
        .await;
    assert_eq!(cached.status, StatusCode::NOT_MODIFIED);
    assert!(cached.body.is_null());
}

#[tokio::test]
async fn token_rotates_until_first_config_then_pairing_completes() {
    let s = setup(1).await;
    let mut tv = s.pair().await;
    let old_token = tv.token.clone();

    let again = s.app.poll(&tv.pairing).await;
    assert_eq!(again.body["status"], "claimed");
    tv.token = again.body["deviceToken"].as_str().unwrap().to_owned();
    assert_ne!(tv.token, old_token);

    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM devices WHERE id = ?")
        .bind(tv.device_id)
        .fetch_one(&s.app.pool)
        .await
        .unwrap();
    assert_eq!(
        stored,
        stayloka_server::auth::service::token_hash(&tv.token)
    );

    let bearer = format!("Bearer {old_token}");
    let stale = s
        .app
        .tv(
            Method::GET,
            "/tv/v1/config",
            &[("authorization", &bearer)],
            None,
        )
        .await;
    assert_eq!(stale.status, StatusCode::UNAUTHORIZED);
    assert_eq!(stale.body["error"]["code"], "unauthorized");

    assert_eq!(
        s.app.tv_get(&tv, "/tv/v1/config").await.status,
        StatusCode::OK
    );
    let done = s.app.poll(&tv.pairing).await;
    assert_eq!(done.body, json!({ "status": "completed" }));
    // Token tetap berlaku setelah selesai.
    assert_eq!(s.app.heartbeat(&tv, json!([])).await.status, StatusCode::OK);
}

#[tokio::test]
async fn poll_requires_the_secret_and_codes_expire() {
    let s = setup(1).await;
    let pairing = s.app.start_pairing(Uuid::now_v7()).await;
    assert_eq!(pairing.code.len(), 6);
    assert!(pairing.code.bytes().all(|b| b.is_ascii_digit()));
    assert_eq!(
        s.app.poll(&pairing).await.body,
        json!({ "status": "waiting" })
    );

    for headers in [vec![], vec![("x-poll-secret", "salah")]] {
        let path = format!("/tv/v1/pairings/{}", pairing.id);
        let response = s.app.tv(Method::GET, &path, &headers, None).await;
        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    sqlx::query(
        "UPDATE pairing_requests SET expires_at = UTC_TIMESTAMP(3) - INTERVAL 1 SECOND WHERE id = ?",
    )
    .bind(pairing.id)
    .execute(&s.app.pool)
    .await
    .unwrap();
    let late = s
        .app
        .claim(&s.property, &s.cookie, &pairing.code, s.room)
        .await;
    assert_eq!(
        late.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        late.body
    );
    assert_eq!(
        s.app.poll(&pairing).await.body,
        json!({ "status": "expired" })
    );
}

#[tokio::test]
async fn a_code_can_be_claimed_only_once() {
    let s = setup(5).await;
    let tv = s.pair().await;
    let again = s
        .app
        .claim(&s.property, &s.cookie, &tv.pairing.code, s.room)
        .await;
    assert_eq!(
        again.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        again.body
    );
}

#[tokio::test]
async fn quota_and_subscription_are_enforced() {
    let s = setup(1).await;
    s.pair().await;
    let pairing = s.app.start_pairing(Uuid::now_v7()).await;
    let over = s
        .app
        .claim(&s.property, &s.cookie, &pairing.code, s.room)
        .await;
    assert_eq!(over.status, StatusCode::CONFLICT);
    assert_eq!(over.body["error"]["code"], "quota_exceeded");
    // Kode tidak hangus: TV masih menunggu.
    assert_eq!(s.app.poll(&pairing).await.body["status"], "waiting");

    for status in ["suspended", "ended", "past_due"] {
        sqlx::query("UPDATE subscriptions SET status = ?, tv_quota = 9 WHERE property_id = ?")
            .bind(status)
            .bind(s.property.id)
            .execute(&s.app.pool)
            .await
            .unwrap();
        let response = s
            .app
            .claim(&s.property, &s.cookie, &pairing.code, s.room)
            .await;
        assert_eq!(
            response.body["error"]["code"], "no_active_subscription",
            "{status}"
        );
    }
}

/// Dua klaim serentak saat sisa kuota satu: hanya satu yang boleh berhasil.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_claims_cannot_exceed_quota() {
    for round in 0..5 {
        let s = setup(1).await;
        let a = s.app.start_pairing(Uuid::now_v7()).await;
        let b = s.app.start_pairing(Uuid::now_v7()).await;
        let (first, second) = tokio::join!(
            s.app.claim(&s.property, &s.cookie, &a.code, s.room),
            s.app.claim(&s.property, &s.cookie, &b.code, s.room),
        );
        let mut statuses = [first.status.as_u16(), second.status.as_u16()];
        statuses.sort_unstable();
        assert_eq!(
            statuses,
            [201, 409],
            "putaran {round}: {} / {}",
            first.body,
            second.body
        );
        let devices: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE property_id = ?")
            .bind(s.property.id)
            .fetch_one(&s.app.pool)
            .await
            .unwrap();
        assert_eq!(devices, 1);
    }
}

#[tokio::test]
async fn repairing_the_same_tv_replaces_it_without_using_more_quota() {
    let s = setup(1).await;
    let install = Uuid::now_v7();
    let first = s.app.start_pairing(install).await;
    let claimed = s
        .app
        .claim(&s.property, &s.cookie, &first.code, s.room)
        .await;
    assert_eq!(claimed.status, StatusCode::CREATED);

    let second = s.app.start_pairing(install).await;
    let replaced = s
        .app
        .claim(&s.property, &s.cookie, &second.code, s.room)
        .await;
    assert_eq!(replaced.status, StatusCode::CREATED, "{}", replaced.body);
    assert_eq!(s.app.poll(&first).await.body["status"], "expired");

    let devices = s.get("/devices").await;
    let active = devices
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["status"] == "active")
        .count();
    assert_eq!(active, 1);
}

/// installId tidak terautentikasi, jadi tidak boleh bisa mencabut TV properti lain.
#[tokio::test]
async fn claiming_a_known_install_id_does_not_revoke_other_property() {
    let victim = setup(1).await;
    let install = Uuid::now_v7();
    let pairing = victim.app.start_pairing(install).await;
    victim
        .app
        .claim(&victim.property, &victim.cookie, &pairing.code, victim.room)
        .await;

    let attacker = setup(1).await;
    let copy = attacker.app.start_pairing(install).await;
    let response = attacker
        .app
        .claim(
            &attacker.property,
            &attacker.cookie,
            &copy.code,
            attacker.room,
        )
        .await;
    assert_eq!(response.status, StatusCode::CREATED);
    assert_eq!(victim.get("/devices").await[0]["status"], "active");
}

#[tokio::test]
async fn revoked_tv_gets_device_revoked_everywhere() {
    let s = setup(1).await;
    let tv = s.pair().await;
    let revoke = s.path(&format!("/devices/{}/revoke", tv.device_id));
    for _ in 0..2 {
        let response = s
            .app
            .request(Method::POST, &revoke, Some(&s.cookie), None)
            .await;
        assert_eq!(response.status, StatusCode::NO_CONTENT);
    }
    for response in [
        s.app.tv_get(&tv, "/tv/v1/config").await,
        s.app.tv_get(&tv, "/tv/v1/live").await,
        s.app.heartbeat(&tv, json!([])).await,
    ] {
        assert_eq!(response.status, StatusCode::UNAUTHORIZED);
        assert_eq!(response.body["error"]["code"], "device_revoked");
    }
    assert_eq!(s.app.poll(&tv.pairing).await.body["status"], "expired");
    // Kuota kembali.
    s.pair().await;
}

#[tokio::test]
async fn tv_endpoints_reject_missing_or_unknown_tokens() {
    let app = TestApp::new().await;
    for headers in [vec![], vec![("authorization", "Bearer palsu")]] {
        for path in ["/tv/v1/config", "/tv/v1/live"] {
            let response = app.tv(Method::GET, path, &headers, None).await;
            assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{path}");
            assert_eq!(response.body["error"]["code"], "unauthorized");
        }
    }
}

#[tokio::test]
async fn heartbeat_reports_service_state_and_online_status() {
    let s = setup(1).await;
    let tv = s.pair().await;
    assert_eq!(s.get("/devices").await[0]["online"], false);

    let beat = s.app.heartbeat(&tv, json!([])).await;
    assert_eq!(beat.status, StatusCode::OK, "{}", beat.body);
    assert_eq!(beat.body["service"], "active");
    let next = beat.body["nextPollSec"].as_u64().unwrap();
    assert!((30..=60).contains(&next), "{next}");
    let device = s.get("/devices").await[0].clone();
    assert_eq!(device["online"], true);
    assert_eq!(device["supportStatus"], "untested");
    assert_eq!(device["brand"], "MerekTes");

    // Offline dihitung saat dibaca.
    sqlx::query(
        "UPDATE devices SET last_seen_at = UTC_TIMESTAMP(3) - INTERVAL 181 SECOND WHERE id = ?",
    )
    .bind(tv.device_id)
    .execute(&s.app.pool)
    .await
    .unwrap();
    assert_eq!(s.get("/devices").await[0]["online"], false);

    for (status, expected) in [
        ("trial", "active"),
        ("past_due", "past_due"),
        ("suspended", "suspended"),
        ("ended", "suspended"),
    ] {
        sqlx::query("UPDATE subscriptions SET status = ? WHERE property_id = ?")
            .bind(status)
            .bind(s.property.id)
            .execute(&s.app.pool)
            .await
            .unwrap();
        let beat = s.app.heartbeat(&tv, json!([])).await;
        assert_eq!(beat.body["service"], expected, "{status}");
    }
}

#[tokio::test]
async fn commands_repeat_until_reported_and_belong_to_one_device() {
    let s = setup(2).await;
    let first = s.pair().await;
    let second = s.pair().await;
    let command = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO device_commands (id, property_id, device_id, type) VALUES (?, ?, ?, 'resync')",
    )
    .bind(command)
    .bind(s.property.id)
    .bind(first.device_id)
    .execute(&s.app.pool)
    .await
    .unwrap();

    let expected = json!([{ "id": command, "type": "resync" }]);
    for _ in 0..2 {
        assert_eq!(
            s.app.heartbeat(&first, json!([])).await.body["commands"],
            expected
        );
    }

    // TV lain tidak menerima dan tidak bisa menyelesaikan perintah itu.
    let done = json!([{ "id": command, "status": "done" }]);
    let other = s.app.heartbeat(&second, done.clone()).await;
    assert_eq!(other.body["commands"], json!([]));
    assert_eq!(
        s.app.heartbeat(&first, json!([])).await.body["commands"],
        expected
    );

    for _ in 0..2 {
        assert_eq!(
            s.app.heartbeat(&first, done.clone()).await.body["commands"],
            json!([])
        );
    }
}

#[tokio::test]
async fn live_follows_the_room_and_each_tv_sees_only_its_own() {
    let s = setup(1).await;
    let tv = s.pair().await;
    let other = setup(1).await;
    let other_tv = other.pair().await;
    other.rename_property("Properti Lain").await;
    other.publish().await;

    let live = s.app.tv_get(&tv, "/tv/v1/live").await;
    assert_eq!(live.status, StatusCode::OK, "{}", live.body);
    assert_eq!(live.body["roomRev"], 0);
    assert!(live.body["stay"].is_null() && live.body["roomTvSources"].is_null());
    assert_eq!(live.body["announcements"], json!([]));

    // Mengubah kamar menaikkan revisi sekali; menyimpan nilai sama tidak menaikkan lagi.
    let room_path = s.path(&format!("/rooms/{}", s.room));
    for _ in 0..2 {
        let response = s
            .app
            .request(
                Method::PATCH,
                &room_path,
                Some(&s.cookie),
                Some(json!({ "number": "205", "name": "Deluxe 205" })),
            )
            .await;
        assert_eq!(response.status, StatusCode::NO_CONTENT);
    }
    assert_eq!(s.app.heartbeat(&tv, json!([])).await.body["roomRev"], 1);
    let updated = s.app.tv_get(&tv, "/tv/v1/live").await;
    assert_eq!(
        updated.body["room"],
        json!({ "number": "205", "name": "Deluxe 205" })
    );

    let mine = s.app.tv_get(&tv, "/tv/v1/config").await;
    let theirs = other.app.tv_get(&other_tv, "/tv/v1/config").await;
    assert_eq!(mine.body["publishNo"], 0);
    assert_eq!(theirs.body["property"]["name"], "Properti Lain");
    assert_ne!(
        mine.body["property"]["name"],
        theirs.body["property"]["name"]
    );
}

#[tokio::test]
async fn capabilities_are_replaced_and_validated() {
    let s = setup(1).await;
    let tv = s.pair().await;
    let bearer = format!("Bearer {}", tv.token);
    let headers = [("authorization", bearer.as_str())];
    let put = async |body: Value| {
        s.app
            .tv(Method::PUT, "/tv/v1/capabilities", &headers, Some(body))
            .await
    };
    let first =
        put(json!({ "capabilities": { "boot_autostart": true, "lock_task": false } })).await;
    assert_eq!(first.status, StatusCode::NO_CONTENT, "{}", first.body);
    let second = put(json!({ "capabilities": { "multicast_ok": true } })).await;
    assert_eq!(second.status, StatusCode::NO_CONTENT);
    let stored: Vec<String> =
        sqlx::query_scalar("SELECT capability FROM device_capabilities WHERE device_id = ?")
            .bind(tv.device_id)
            .fetch_all(&s.app.pool)
            .await
            .unwrap();
    assert_eq!(stored, ["multicast_ok"]);

    let long = "x".repeat(65);
    let invalid = put(json!({ "capabilities": { long: true } })).await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid.body["error"]["code"], "validation_failed");
}
