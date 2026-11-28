//! Isolasi tenant. Setiap endpoint `/api/v1/properties/{property_id}...` WAJIB
//! punya baris di `cases()`; tes `every_property_route_has_a_case` menjaganya.

mod common;

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use common::{Call, ORIGIN, PASSWORD, Property, TestApp, id_of, png, unique_email};
use serde_json::{Value, json};
use stayloka_server::{http, tenancy::Role};
use uuid::Uuid;

const PREFIX: &str = "/api/v1/properties/{property_id}";

struct Case {
    method: Method,
    /// Sama persis dengan path di OpenAPI.
    template: &'static str,
    body: Option<Value>,
    /// Status jika dipanggil owner properti itu sendiri.
    allowed: StatusCode,
    minimum_role: Role,
}

/// ID milik properti sasaran yang dipakai pada path dan body.
struct Fixture {
    membership: Uuid,
    room: Uuid,
    device: Uuid,
    /// Kode TV yang masih menunggu diklaim.
    code: String,
    /// Gambar siap pakai.
    image: Uuid,
    /// Sudah diunggah, menunggu `complete`.
    media: Uuid,
    /// Menu berisi konten, dan menu kosong yang aman dihapus.
    parent_menu: Uuid,
    menu: Uuid,
    content: Uuid,
    /// Kategori berisi kanal, dan kategori kosong yang aman dihapus.
    parent_category: Uuid,
    category: Uuid,
    channel: Uuid,
    /// Sumber yang ditugaskan, dan sumber bebas yang aman dihapus.
    used_source: Uuid,
    source: Uuid,
}

impl Fixture {
    /// ID acak, untuk properti yang tidak ada.
    fn unknown() -> Self {
        Self {
            membership: Uuid::now_v7(),
            room: Uuid::now_v7(),
            device: Uuid::now_v7(),
            code: "000000".into(),
            image: Uuid::now_v7(),
            media: Uuid::now_v7(),
            parent_menu: Uuid::now_v7(),
            menu: Uuid::now_v7(),
            content: Uuid::now_v7(),
            parent_category: Uuid::now_v7(),
            category: Uuid::now_v7(),
            channel: Uuid::now_v7(),
            used_source: Uuid::now_v7(),
            source: Uuid::now_v7(),
        }
    }
}

impl Case {
    fn path(&self, property_id: &str, fixture: &Fixture) -> String {
        self.template
            .replace("{property_id}", property_id)
            .replace("{membership_id}", &fixture.membership.to_string())
            .replace("{room_id}", &fixture.room.to_string())
            .replace("{device_id}", &fixture.device.to_string())
            .replace("{media_id}", &fixture.media.to_string())
            .replace("{menu_id}", &fixture.menu.to_string())
            .replace("{content_id}", &fixture.content.to_string())
            .replace("{version_no}", "1")
            .replace("{category_id}", &fixture.category.to_string())
            .replace("{channel_id}", &fixture.channel.to_string())
            .replace("{source_id}", &fixture.source.to_string())
    }

    fn label(&self) -> String {
        format!("{} {}", self.method, self.template)
    }

    fn has_child_id(&self) -> bool {
        self.template.matches('{').count() > 1
    }
}

fn case(
    method: Method,
    template: &'static str,
    body: Option<Value>,
    allowed: StatusCode,
    minimum_role: Role,
) -> Case {
    Case {
        method,
        template,
        body,
        allowed,
        minimum_role,
    }
}

macro_rules! path {
    ($suffix:literal) => {
        concat!("/api/v1/properties/{property_id}", $suffix)
    };
}

fn theme_body(logo: Uuid) -> Value {
    json!({
        "layoutTemplate": "hotel",
        "colors": { "primary": "#17224D", "accent": "#FF6B4A", "background": "#F4F5FA" },
        "logoMediaId": logo, "backgroundMediaId": null
    })
}

fn menu_body() -> Value {
    json!({ "type": "info", "label": { "id": "Info", "en": "Info" }, "sortOrder": 1, "enabled": true })
}

fn content_body(menu: Uuid, media: Uuid) -> Value {
    json!({
        "menuId": menu, "type": "contact", "title": { "id": "Kontak", "en": "Contact" },
        "body": { "phone": "0" }, "mediaId": media, "startsAt": null, "endsAt": null,
        "sortOrder": 1, "enabled": true
    })
}

fn category_body() -> Value {
    json!({ "name": "Kategori", "sortOrder": 1 })
}

fn channel_body(number: u32, category: Uuid, logo: Uuid) -> Value {
    json!({
        "categoryId": category, "number": number, "name": "Kanal", "logoMediaId": logo,
        "streamUrl": "udp://@239.0.0.1:1234", "protocol": "udp", "enabled": true
    })
}

fn source_body() -> Value {
    json!({ "mode": "IPTV", "label": "Sumber", "config": {}, "enabled": true })
}

fn room_assignment(room: Uuid, source: Uuid) -> Value {
    json!({ "scope": "room", "deviceProfileId": null, "roomId": room, "tvSourceIds": [source] })
}

/// Urutan penting untuk kontrol positif: pencabutan dilakukan setelah klaim.
fn cases(f: &Fixture) -> Vec<Case> {
    use Method as M;
    use Role::{Admin, Owner, Staff};
    use StatusCode as S;
    vec![
        case(M::GET, path!(""), None, S::OK, Staff),
        case(
            M::PATCH,
            path!(""),
            Some(json!({ "name": "Nama Baru" })),
            S::OK,
            Admin,
        ),
        case(M::GET, path!("/users"), None, S::OK, Owner),
        case(
            M::POST,
            path!("/users"),
            Some(json!({ "email": unique_email("baru"), "password": PASSWORD, "role": "staff" })),
            S::CREATED,
            Owner,
        ),
        case(
            M::DELETE,
            path!("/users/{membership_id}"),
            None,
            S::NO_CONTENT,
            Owner,
        ),
        case(M::GET, path!("/rooms"), None, S::OK, Staff),
        case(
            M::POST,
            path!("/rooms"),
            Some(json!({ "number": "901", "name": "Kamar Baru" })),
            S::CREATED,
            Admin,
        ),
        case(
            M::PATCH,
            path!("/rooms/{room_id}"),
            Some(json!({ "number": "902", "name": "Diganti" })),
            S::NO_CONTENT,
            Admin,
        ),
        case(M::GET, path!("/devices"), None, S::OK, Staff),
        case(
            M::POST,
            path!("/devices/claim"),
            Some(json!({ "code": f.code, "roomId": f.room })),
            S::CREATED,
            Admin,
        ),
        case(
            M::POST,
            path!("/devices/{device_id}/revoke"),
            None,
            S::NO_CONTENT,
            Admin,
        ),
        case(M::POST, path!("/publish"), None, S::CREATED, Admin),
        case(M::GET, path!("/publish-versions"), None, S::OK, Admin),
        case(
            M::POST,
            path!("/publish-versions/{version_no}/republish"),
            None,
            S::CREATED,
            Admin,
        ),
        case(
            M::POST,
            path!("/media/uploads"),
            Some(json!({ "mime": "image/png", "sizeBytes": 100 })),
            S::CREATED,
            Admin,
        ),
        case(
            M::POST,
            path!("/media/{media_id}/complete"),
            None,
            S::OK,
            Admin,
        ),
        case(M::GET, path!("/theme"), None, S::OK, Admin),
        case(
            M::PUT,
            path!("/theme"),
            Some(theme_body(f.image)),
            S::NO_CONTENT,
            Admin,
        ),
        case(M::GET, path!("/menus"), None, S::OK, Admin),
        case(
            M::POST,
            path!("/menus"),
            Some(menu_body()),
            S::CREATED,
            Admin,
        ),
        case(
            M::PUT,
            path!("/menus/{menu_id}"),
            Some(menu_body()),
            S::NO_CONTENT,
            Admin,
        ),
        case(M::GET, path!("/contents"), None, S::OK, Admin),
        case(
            M::POST,
            path!("/contents"),
            Some(content_body(f.parent_menu, f.image)),
            S::CREATED,
            Admin,
        ),
        case(
            M::PUT,
            path!("/contents/{content_id}"),
            Some(content_body(f.parent_menu, f.image)),
            S::NO_CONTENT,
            Admin,
        ),
        case(
            M::DELETE,
            path!("/contents/{content_id}"),
            None,
            S::NO_CONTENT,
            Admin,
        ),
        case(
            M::DELETE,
            path!("/menus/{menu_id}"),
            None,
            S::NO_CONTENT,
            Admin,
        ),
        case(M::GET, path!("/channel-categories"), None, S::OK, Admin),
        case(
            M::POST,
            path!("/channel-categories"),
            Some(category_body()),
            S::CREATED,
            Admin,
        ),
        case(
            M::PUT,
            path!("/channel-categories/{category_id}"),
            Some(category_body()),
            S::NO_CONTENT,
            Admin,
        ),
        case(M::GET, path!("/channels"), None, S::OK, Admin),
        case(
            M::POST,
            path!("/channels"),
            Some(channel_body(800, f.parent_category, f.image)),
            S::CREATED,
            Admin,
        ),
        case(
            M::PUT,
            path!("/channels/{channel_id}"),
            Some(channel_body(801, f.parent_category, f.image)),
            S::NO_CONTENT,
            Admin,
        ),
        case(
            M::POST,
            path!("/channels/import"),
            Some(json!({ "content": "#EXTINF:-1,Impor\nudp://@239.9.9.9:9\n" })),
            S::OK,
            Admin,
        ),
        case(M::GET, path!("/tv-sources"), None, S::OK, Admin),
        case(
            M::POST,
            path!("/tv-sources"),
            Some(source_body()),
            S::CREATED,
            Admin,
        ),
        case(
            M::PUT,
            path!("/tv-sources/{source_id}"),
            Some(source_body()),
            S::NO_CONTENT,
            Admin,
        ),
        case(M::GET, path!("/tv-source-assignments"), None, S::OK, Admin),
        case(
            M::PUT,
            path!("/tv-source-assignments"),
            Some(room_assignment(f.room, f.used_source)),
            S::NO_CONTENT,
            Admin,
        ),
        case(M::GET, path!("/device-profiles"), None, S::OK, Admin),
        case(
            M::DELETE,
            path!("/channels/{channel_id}"),
            None,
            S::NO_CONTENT,
            Admin,
        ),
        case(
            M::DELETE,
            path!("/channel-categories/{category_id}"),
            None,
            S::NO_CONTENT,
            Admin,
        ),
        case(
            M::DELETE,
            path!("/tv-sources/{source_id}"),
            None,
            S::NO_CONTENT,
            Admin,
        ),
    ]
}

#[test]
fn every_property_route_has_a_case() {
    let document = serde_json::to_value(http::openapi()).unwrap();
    let documented: BTreeSet<String> = document["paths"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(path, _)| path.starts_with(PREFIX))
        .flat_map(|(path, item)| {
            item.as_object()
                .unwrap()
                .keys()
                .map(move |method| format!("{} {path}", method.to_uppercase()))
        })
        .collect();
    let tested: BTreeSet<String> = cases(&Fixture::unknown()).iter().map(Case::label).collect();

    assert!(!documented.is_empty());
    assert_eq!(
        documented, tested,
        "route (kiri) dan tes isolasi (kanan) harus sama"
    );
}

struct Victim {
    property: Property,
    owner_cookie: String,
    fixture: Fixture,
}

async fn victim(app: &TestApp, organization_id: Uuid) -> Victim {
    let property = app.property(organization_id).await;
    app.subscription(&property, 5, "active").await;
    let (_, _, owner_cookie) = app.member(&property, Role::Owner).await;
    // Membership staf menjadi sasaran DELETE.
    let (_, membership, _) = app.member(&property, Role::Staff).await;
    let room = app.room(&property, &owner_cookie).await;
    let device = app
        .paired_device(&property, &owner_cookie, room)
        .await
        .device_id;
    let code = app.start_pairing(Uuid::now_v7()).await.code;

    let image = app.upload_image(&property, &owner_cookie, &png(8, 8)).await;
    let media = app
        .pending_upload(&property, &owner_cookie, &png(9, 9))
        .await;
    let create = async |suffix: &str, body: Value| {
        let path = format!("/api/v1/properties/{}{suffix}", property.id);
        let response = app
            .request(Method::POST, path, Some(&owner_cookie), Some(body))
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        id_of(&response.body["id"])
    };
    let parent_menu = create("/menus", menu_body()).await;
    let menu = create("/menus", menu_body()).await;
    let content = create("/contents", content_body(parent_menu, image)).await;
    let parent_category = create("/channel-categories", category_body()).await;
    let category = create("/channel-categories", category_body()).await;
    let channel = create("/channels", channel_body(1, parent_category, image)).await;
    let used_source = create("/tv-sources", source_body()).await;
    let source = create("/tv-sources", source_body()).await;
    // Versi 1, sasaran rollback.
    let publish = format!("/api/v1/properties/{}/publish", property.id);
    let published = app
        .request(Method::POST, publish, Some(&owner_cookie), None)
        .await;
    assert_eq!(published.status, StatusCode::CREATED, "{}", published.body);

    Victim {
        property,
        owner_cookie,
        fixture: Fixture {
            membership,
            room,
            device,
            code,
            image,
            media,
            parent_menu,
            menu,
            content,
            parent_category,
            category,
            channel,
            used_source,
            source,
        },
    }
}

/// Penyerang adalah owner sah di propertinya sendiri.
async fn assert_cannot_reach(app: &TestApp, attacker_cookie: &str, target: &Victim) {
    let before = app.snapshot(&target.property).await;
    for case in cases(&target.fixture) {
        let path = case.path(&target.property.id.to_string(), &target.fixture);
        let response = app
            .request(
                case.method.clone(),
                path,
                Some(attacker_cookie),
                case.body.clone(),
            )
            .await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", case.label());
        assert_eq!(
            response.body["error"]["code"],
            "not_found",
            "{}",
            case.label()
        );
    }
    assert_eq!(before, app.snapshot(&target.property).await, "data berubah");

    // Kontrol: permintaan yang sama sah bila dilakukan pemiliknya, sehingga 404
    // di atas memang karena isolasi, bukan karena permintaannya salah.
    for case in cases(&target.fixture) {
        let path = case.path(&target.property.id.to_string(), &target.fixture);
        let response = app
            .request(
                case.method.clone(),
                path,
                Some(&target.owner_cookie),
                case.body.clone(),
            )
            .await;
        assert_eq!(
            response.status,
            case.allowed,
            "{} {}",
            case.label(),
            response.body
        );
    }
}

#[tokio::test]
async fn owner_of_other_organization_gets_404() {
    let app = TestApp::new().await;
    let mine = app.property(app.organization().await).await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;
    let target = victim(&app, app.organization().await).await;
    assert_cannot_reach(&app, &cookie, &target).await;
}

#[tokio::test]
async fn owner_of_sibling_property_gets_404() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let mine = app.property(organization).await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;
    let target = victim(&app, organization).await;
    assert_cannot_reach(&app, &cookie, &target).await;
}

#[tokio::test]
async fn organization_wide_owner_cannot_leave_the_organization() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let first = app.property(organization).await;
    let second = app.property(organization).await;
    let user = app.user(false).await;
    app.membership(&user, organization, None, Role::Owner).await;
    let cookie = app.login(&user).await;

    for property in [&first, &second] {
        let response = app
            .request(
                Method::GET,
                format!("/api/v1/properties/{}", property.id),
                Some(&cookie),
                None,
            )
            .await;
        assert_eq!(response.status, StatusCode::OK);
    }
    let target = victim(&app, app.organization().await).await;
    assert_cannot_reach(&app, &cookie, &target).await;
}

/// ID milik properti lain diselipkan di URL properti sendiri.
#[tokio::test]
async fn foreign_child_id_under_own_property_gets_404() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let mine = app.property(organization).await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;

    for other_organization in [organization, app.organization().await] {
        let target = victim(&app, other_organization).await;
        let before = app.snapshot(&target.property).await;
        for case in cases(&target.fixture).iter().filter(|c| c.has_child_id()) {
            let path = case.path(&mine.id.to_string(), &target.fixture);
            let response = app
                .request(case.method.clone(), path, Some(&cookie), case.body.clone())
                .await;
            assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", case.label());
        }
        assert_eq!(before, app.snapshot(&target.property).await);
    }
}

/// Akses tingkat organisasi tidak boleh dicabut lewat route satu properti.
#[tokio::test]
async fn property_owner_cannot_remove_organization_wide_membership() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let mine = app.property(organization).await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;
    let group_owner = app.user(false).await;
    let membership = app
        .membership(&group_owner, organization, None, Role::Owner)
        .await;

    let response = app
        .request(
            Method::DELETE,
            format!("/api/v1/properties/{}/users/{membership}", mine.id),
            Some(&cookie),
            None,
        )
        .await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memberships WHERE id = ?")
        .bind(membership)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(remaining, 1);
}

#[tokio::test]
async fn anonymous_gets_401() {
    let app = TestApp::new().await;
    let target = victim(&app, app.organization().await).await;
    let before = app.snapshot(&target.property).await;
    for case in cases(&target.fixture) {
        let path = case.path(&target.property.id.to_string(), &target.fixture);
        let response = app
            .request(case.method.clone(), path, None, case.body.clone())
            .await;
        assert_eq!(
            response.status,
            StatusCode::UNAUTHORIZED,
            "{}",
            case.label()
        );
    }
    assert_eq!(before, app.snapshot(&target.property).await);
}

#[tokio::test]
async fn unknown_or_malformed_property_id_gets_404() {
    let app = TestApp::new().await;
    let mine = app.property(app.organization().await).await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;
    for property_id in [Uuid::now_v7().to_string(), "bukan-uuid".to_owned()] {
        let fixture = Fixture::unknown();
        for case in cases(&fixture) {
            let path = case.path(&property_id, &fixture);
            let response = app
                .request(case.method.clone(), path, Some(&cookie), case.body.clone())
                .await;
            assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", case.label());
        }
    }
}

#[tokio::test]
async fn insufficient_role_gets_403_without_changes() {
    let app = TestApp::new().await;
    let target = victim(&app, app.organization().await).await;
    for role in [Role::Staff, Role::Admin] {
        let (_, _, cookie) = app.member(&target.property, role).await;
        let before = app.snapshot(&target.property).await;
        for case in cases(&target.fixture)
            .iter()
            .filter(|c| c.minimum_role > role)
        {
            let path = case.path(&target.property.id.to_string(), &target.fixture);
            let response = app
                .request(case.method.clone(), path, Some(&cookie), case.body.clone())
                .await;
            assert_eq!(
                response.status,
                StatusCode::FORBIDDEN,
                "{role:?} {}",
                case.label()
            );
        }
        assert_eq!(before, app.snapshot(&target.property).await);
    }
}

#[tokio::test]
async fn platform_admin_can_reach_any_property() {
    let app = TestApp::new().await;
    let target = victim(&app, app.organization().await).await;
    let admin = app.user(true).await;
    let cookie = app.login(&admin).await;
    for case in cases(&target.fixture) {
        let path = case.path(&target.property.id.to_string(), &target.fixture);
        let response = app
            .request(case.method.clone(), path, Some(&cookie), case.body.clone())
            .await;
        assert_eq!(
            response.status,
            case.allowed,
            "{} {}",
            case.label(),
            response.body
        );
    }
}

#[tokio::test]
async fn foreign_origin_is_rejected_on_every_mutation() {
    let app = TestApp::new().await;
    let target = victim(&app, app.organization().await).await;
    let before = app.snapshot(&target.property).await;
    for case in cases(&target.fixture)
        .iter()
        .filter(|c| c.method != Method::GET)
    {
        for origin in [
            None,
            Some("https://evil.example"),
            Some("http://cms.test.evil.example"),
        ] {
            assert_ne!(origin, Some(ORIGIN));
            let response = app
                .send(Call {
                    method: case.method.clone(),
                    path: case.path(&target.property.id.to_string(), &target.fixture),
                    cookie: Some(&target.owner_cookie),
                    origin,
                    body: case.body.clone(),
                })
                .await;
            assert_eq!(response.status, StatusCode::FORBIDDEN, "{}", case.label());
            assert_eq!(response.body["error"]["code"], "forbidden_origin");
        }
    }
    assert_eq!(before, app.snapshot(&target.property).await);
}

/// ID asing juga bisa diselipkan lewat body, bukan hanya path.
#[tokio::test]
async fn claim_into_foreign_room_under_own_property_gets_404() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let mine = app.property(organization).await;
    app.subscription(&mine, 5, "active").await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;

    for other_organization in [organization, app.organization().await] {
        let target = victim(&app, other_organization).await;
        let before = app.snapshot(&target.property).await;
        let response = app
            .claim(&mine, &cookie, &target.fixture.code, target.fixture.room)
            .await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
        assert_eq!(before, app.snapshot(&target.property).await);
    }
}

/// Menu dan gambar milik properti lain diselipkan di body, di bawah URL sendiri.
#[tokio::test]
async fn foreign_menu_or_media_in_body_gets_404() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let mine = app.property(organization).await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;
    let own_image = app.upload_image(&mine, &cookie, &png(4, 4)).await;

    for other_organization in [organization, app.organization().await] {
        let target = victim(&app, other_organization).await;
        let before = app.snapshot(&target.property).await;
        let mut foreign_menu = content_body(target.fixture.parent_menu, own_image);
        foreign_menu["mediaId"] = Value::Null;
        let mut foreign_media = content_body(Uuid::now_v7(), target.fixture.image);
        foreign_media["menuId"] = Value::Null;
        for (method, suffix, body) in [
            (Method::POST, "/contents", foreign_menu),
            (Method::POST, "/contents", foreign_media),
            (Method::PUT, "/theme", theme_body(target.fixture.image)),
        ] {
            let path = format!("/api/v1/properties/{}{suffix}", mine.id);
            let response = app.request(method, path, Some(&cookie), Some(body)).await;
            assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
        }
        assert_eq!(before, app.snapshot(&target.property).await);
    }
}

/// Kategori, logo, kamar, dan sumber milik properti lain di body = 404.
#[tokio::test]
async fn foreign_broadcast_ids_in_body_get_404() {
    let app = TestApp::new().await;
    let organization = app.organization().await;
    let mine = app.property(organization).await;
    let (_, _, cookie) = app.member(&mine, Role::Owner).await;
    let own_room = app.room(&mine, &cookie).await;
    let own_source = {
        let path = format!("/api/v1/properties/{}/tv-sources", mine.id);
        let response = app
            .request(Method::POST, path, Some(&cookie), Some(source_body()))
            .await;
        id_of(&response.body["id"])
    };

    for other_organization in [organization, app.organization().await] {
        let target = victim(&app, other_organization).await;
        let before = app.snapshot(&target.property).await;
        let f = &target.fixture;
        let mut foreign_category = channel_body(10, f.parent_category, f.image);
        foreign_category["logoMediaId"] = Value::Null;
        let mut foreign_logo = channel_body(11, Uuid::now_v7(), f.image);
        foreign_logo["categoryId"] = Value::Null;
        let mut foreign_profile_default = room_assignment(own_room, f.used_source);
        foreign_profile_default["scope"] = json!("property");
        foreign_profile_default["roomId"] = Value::Null;
        for (method, suffix, body) in [
            (Method::POST, "/channels", foreign_category),
            (Method::POST, "/channels", foreign_logo),
            (
                Method::PUT,
                "/tv-source-assignments",
                room_assignment(f.room, own_source),
            ),
            (
                Method::PUT,
                "/tv-source-assignments",
                room_assignment(own_room, f.used_source),
            ),
            (
                Method::PUT,
                "/tv-source-assignments",
                foreign_profile_default,
            ),
        ] {
            let path = format!("/api/v1/properties/{}{suffix}", mine.id);
            let response = app.request(method, path, Some(&cookie), Some(body)).await;
            assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
        }
        assert_eq!(before, app.snapshot(&target.property).await);
    }
}
