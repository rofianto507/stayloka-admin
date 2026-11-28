//! Perkakas tes. Tes berjalan di database sungguhan (TEST_DATABASE_URL) dan
//! membuat data acak sendiri, jadi aman dijalankan paralel.
#![allow(dead_code)]

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::MySqlPool;
use stayloka_server::{
    auth::{password, repo as auth_repo},
    config::Config,
    db,
    http::{AppState, app},
    modules::platform::repo,
    tenancy::Role,
};
use tower::ServiceExt;
use uuid::Uuid;

pub const ORIGIN: &str = "http://cms.test";
pub const MEDIA_BASE: &str = "http://media.test/media";
pub const PASSWORD: &str = "kata-sandi-tes-123";

pub struct TestApp {
    pub pool: MySqlPool,
    router: Router,
}

pub struct User {
    pub id: Uuid,
    pub email: String,
}

pub struct Property {
    pub organization_id: Uuid,
    pub id: Uuid,
}

pub struct Response {
    pub status: StatusCode,
    pub body: Value,
    pub set_cookie: Option<String>,
    pub etag: Option<String>,
}

pub struct Pairing {
    pub id: Uuid,
    pub code: String,
    pub poll_secret: String,
}

pub struct Tv {
    pub device_id: Uuid,
    pub token: String,
    pub pairing: Pairing,
}

/// PNG minimal: signature dan header IHDR, cukup untuk dikenali sebagai gambar.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

pub fn id_of(value: &Value) -> Uuid {
    value.as_str().unwrap().parse().unwrap()
}

pub struct Call<'a> {
    pub method: Method,
    pub path: String,
    pub cookie: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub body: Option<Value>,
}

pub fn unique_email(prefix: &str) -> String {
    format!("{prefix}-{}@example.test", Uuid::now_v7().simple())
}

impl TestApp {
    pub async fn new() -> Self {
        dotenvy::dotenv().ok();
        let url = std::env::var("TEST_DATABASE_URL")
            .expect("TEST_DATABASE_URL wajib diisi; tes tidak boleh dilewati diam-diam");
        let pool = db::connect(&url, 5).await.expect("koneksi database tes");
        db::migrate(&pool).await.expect("migrasi database tes");
        let config = Config {
            bind_addr: "127.0.0.1:0".into(),
            cms_origin: ORIGIN.into(),
            media_dir: std::env::temp_dir().join("stayloka-test-media"),
            media_base_url: MEDIA_BASE.into(),
        };
        let router = app(AppState {
            pool: pool.clone(),
            config,
        });
        Self { pool, router }
    }

    pub async fn organization(&self) -> Uuid {
        let mut conn = self.pool.acquire().await.unwrap();
        repo::insert_organization(&mut conn, "Organisasi Tes")
            .await
            .unwrap()
    }

    pub async fn property(&self, organization_id: Uuid) -> Property {
        let mut conn = self.pool.acquire().await.unwrap();
        let id = repo::insert_property(&mut conn, organization_id, "Properti Tes", "hotel")
            .await
            .unwrap();
        Property {
            organization_id,
            id,
        }
    }

    pub async fn user(&self, platform_admin: bool) -> User {
        let email = unique_email("user");
        let hash = password::hash(PASSWORD.into()).await.unwrap();
        let mut conn = self.pool.acquire().await.unwrap();
        let id = auth_repo::insert_user(&mut conn, &email, &hash, platform_admin)
            .await
            .unwrap();
        User { id, email }
    }

    /// `property_id` None = akses ke seluruh organisasi.
    pub async fn membership(
        &self,
        user: &User,
        organization_id: Uuid,
        property_id: Option<Uuid>,
        role: Role,
    ) -> Uuid {
        let mut conn = self.pool.acquire().await.unwrap();
        repo::insert_membership(&mut conn, user.id, organization_id, property_id, role)
            .await
            .unwrap()
    }

    /// Pengguna baru dengan satu peran pada properti, beserta cookie sesinya.
    pub async fn member(&self, property: &Property, role: Role) -> (User, Uuid, String) {
        let user = self.user(false).await;
        let membership_id = self
            .membership(&user, property.organization_id, Some(property.id), role)
            .await;
        let cookie = self.login(&user).await;
        (user, membership_id, cookie)
    }

    pub async fn send(&self, call: Call<'_>) -> Response {
        let mut request = Request::builder().method(call.method).uri(call.path);
        if let Some(cookie) = call.cookie {
            request = request.header(header::COOKIE, cookie);
        }
        if let Some(origin) = call.origin {
            request = request.header(header::ORIGIN, origin);
        }
        self.dispatch(request, call.body).await
    }

    async fn dispatch(
        &self,
        mut request: axum::http::request::Builder,
        body: Option<Value>,
    ) -> Response {
        let body = match body {
            Some(value) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let response = self
            .router
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let etag = response
            .headers()
            .get(header::ETAG)
            .map(|v| v.to_str().unwrap().to_owned());
        let set_cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .map(|v| v.to_str().unwrap().to_owned());
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Response {
            status,
            body,
            set_cookie,
            etag,
        }
    }

    pub async fn request(
        &self,
        method: Method,
        path: impl Into<String>,
        cookie: Option<&str>,
        body: Option<Value>,
    ) -> Response {
        self.send(Call {
            method,
            path: path.into(),
            cookie,
            origin: Some(ORIGIN),
            body,
        })
        .await
    }

    pub async fn login(&self, user: &User) -> String {
        let response = self
            .request(
                Method::POST,
                "/api/v1/auth/login",
                None,
                Some(json!({ "email": user.email, "password": PASSWORD })),
            )
            .await;
        assert_eq!(response.status, StatusCode::NO_CONTENT, "{}", response.body);
        let cookie = response.set_cookie.expect("cookie sesi");
        cookie.split(';').next().unwrap().to_owned()
    }

    pub async fn subscription(&self, property: &Property, tv_quota: u32, status: &str) {
        let mut conn = self.pool.acquire().await.unwrap();
        repo::insert_subscription(&mut conn, property.id, "tes", tv_quota, 30, status)
            .await
            .unwrap();
    }

    pub async fn room(&self, property: &Property, cookie: &str) -> Uuid {
        let number = Uuid::now_v7().simple().to_string()[20..].to_owned();
        let response = self
            .request(
                Method::POST,
                format!("/api/v1/properties/{}/rooms", property.id),
                Some(cookie),
                Some(json!({ "number": number, "name": "Kamar Tes" })),
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        id_of(&response.body["id"])
    }

    /// Permintaan dari TV: tanpa cookie dan tanpa Origin.
    pub async fn tv(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> Response {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.dispatch(request, body).await
    }

    pub async fn start_pairing(&self, install_id: Uuid) -> Pairing {
        let response = self
            .tv(
                Method::POST,
                "/tv/v1/pairings",
                &[],
                Some(json!({
                    "installId": install_id,
                    "appVersion": "1.0.0",
                    "hardware": {
                        "brand": "MerekTes", "model": "Box1",
                        "androidVersion": "11", "sdkInt": 30, "isAndroidTv": true
                    }
                })),
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        let text = |key: &str| response.body[key].as_str().unwrap().to_owned();
        Pairing {
            id: id_of(&response.body["pairingId"]),
            code: text("code"),
            poll_secret: text("pollSecret"),
        }
    }

    pub async fn poll(&self, pairing: &Pairing) -> Response {
        self.tv(
            Method::GET,
            &format!("/tv/v1/pairings/{}", pairing.id),
            &[("x-poll-secret", &pairing.poll_secret)],
            None,
        )
        .await
    }

    pub async fn claim(
        &self,
        property: &Property,
        cookie: &str,
        code: &str,
        room_id: Uuid,
    ) -> Response {
        self.request(
            Method::POST,
            format!("/api/v1/properties/{}/devices/claim", property.id),
            Some(cookie),
            Some(json!({ "code": code, "roomId": room_id })),
        )
        .await
    }

    /// Pairing lengkap sampai TV memegang token.
    pub async fn paired_device(&self, property: &Property, cookie: &str, room_id: Uuid) -> Tv {
        let pairing = self.start_pairing(Uuid::now_v7()).await;
        let claimed = self.claim(property, cookie, &pairing.code, room_id).await;
        assert_eq!(claimed.status, StatusCode::CREATED, "{}", claimed.body);
        let polled = self.poll(&pairing).await;
        assert_eq!(polled.body["status"], "claimed", "{}", polled.body);
        Tv {
            device_id: id_of(&claimed.body["id"]),
            token: polled.body["deviceToken"].as_str().unwrap().to_owned(),
            pairing,
        }
    }

    pub async fn tv_get(&self, tv: &Tv, path: &str) -> Response {
        let bearer = format!("Bearer {}", tv.token);
        self.tv(Method::GET, path, &[("authorization", &bearer)], None)
            .await
    }

    pub async fn heartbeat(&self, tv: &Tv, command_results: Value) -> Response {
        let bearer = format!("Bearer {}", tv.token);
        self.tv(
            Method::POST,
            "/tv/v1/heartbeat",
            &[("authorization", &bearer)],
            Some(json!({
                "appVersion": "1.0.0",
                "applied": { "publishNo": 0, "propertyRev": 0, "roomRev": 0 },
                "commandResults": command_results
            })),
        )
        .await
    }

    /// Upload biner seperti ke presigned URL: tanpa cookie.
    pub async fn put_bytes(&self, url: &str, bytes: Vec<u8>) -> Response {
        let request = Request::builder()
            .method(Method::PUT)
            .uri(url)
            .body(Body::from(bytes))
            .unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Response {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            set_cookie: None,
            etag: None,
        }
    }

    /// Mendaftarkan upload dan mengirim isinya, tanpa menyelesaikannya.
    pub async fn pending_upload(&self, property: &Property, cookie: &str, bytes: &[u8]) -> Uuid {
        let ticket = self
            .request(
                Method::POST,
                format!("/api/v1/properties/{}/media/uploads", property.id),
                Some(cookie),
                Some(json!({ "mime": "image/png", "sizeBytes": bytes.len() })),
            )
            .await;
        assert_eq!(ticket.status, StatusCode::CREATED, "{}", ticket.body);
        let url = ticket.body["uploadUrl"].as_str().unwrap();
        let put = self.put_bytes(url, bytes.to_vec()).await;
        assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
        id_of(&ticket.body["mediaId"])
    }

    pub async fn upload_image(&self, property: &Property, cookie: &str, bytes: &[u8]) -> Uuid {
        let media_id = self.pending_upload(property, cookie, bytes).await;
        let done = self
            .request(
                Method::POST,
                format!(
                    "/api/v1/properties/{}/media/{media_id}/complete",
                    property.id
                ),
                Some(cookie),
                None,
            )
            .await;
        assert_eq!(done.status, StatusCode::OK, "{}", done.body);
        media_id
    }

    /// Seluruh data properti yang bisa diubah lewat API, untuk membandingkan sebelum/sesudah.
    pub async fn snapshot(&self, property: &Property) -> String {
        let row: (String, String, String) =
            sqlx::query_as("SELECT name, type, timezone FROM properties WHERE id = ?")
                .bind(property.id)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let members: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT id, user_id, role FROM memberships WHERE property_id = ? ORDER BY id",
        )
        .bind(property.id)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let audits: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE property_id = ?")
                .bind(property.id)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let rooms: Vec<(Uuid, String, String, u64)> = sqlx::query_as(
            "SELECT id, number, name, live_rev FROM rooms WHERE property_id = ? ORDER BY id",
        )
        .bind(property.id)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let devices: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT id, room_id, status FROM devices WHERE property_id = ? ORDER BY id",
        )
        .bind(property.id)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let publish_no: u32 =
            sqlx::query_scalar("SELECT current_publish_no FROM properties WHERE id = ?")
                .bind(property.id)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let broadcast: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM channel_categories WHERE property_id = ?),                     (SELECT COUNT(*) FROM channels WHERE property_id = ?),                     (SELECT COUNT(*) FROM tv_sources WHERE property_id = ?),                     (SELECT COUNT(*) FROM tv_source_assignments WHERE property_id = ?)",
        )
        .bind(property.id)
        .bind(property.id)
        .bind(property.id)
        .bind(property.id)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let drafts: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM themes WHERE property_id = ?), \
                    (SELECT COUNT(*) FROM menus WHERE property_id = ?), \
                    (SELECT COUNT(*) FROM contents WHERE property_id = ?), \
                    (SELECT COUNT(*) FROM media WHERE property_id = ? AND status = 'ready')",
        )
        .bind(property.id)
        .bind(property.id)
        .bind(property.id)
        .bind(property.id)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        format!(
            "{broadcast:?} {drafts:?} {row:?} {members:?} {rooms:?} {devices:?} publish={publish_no} audit={audits}"
        )
    }
}
