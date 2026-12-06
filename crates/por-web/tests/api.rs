use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use por_data::{GameData, ImageCache};
use por_web::{AppState, router};
use tower::ServiceExt;

fn state() -> AppState {
    AppState {
        data: Arc::new(GameData::builtin()),
        images: ImageCache::new(std::env::temp_dir().join("por-web-test-images")).unwrap(),
        image_base_url: "/img".into(),
    }
}

fn sample_code() -> String {
    por_pob::encode_pob_code(por_web::SAMPLE_BUILD_XML).unwrap()
}

async fn call(req: Request<Body>) -> (StatusCode, serde_json::Value) {
    let resp = router(state()).oneshot(req).await.unwrap();
    let status = resp.status();
    let body = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    (status, json)
}

fn post(uri: &str, body: serde_json::Value) -> Request<Body> {
    Request::post(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn build_endpoint_returns_gear_with_art() {
    let (status, json) = call(post(
        "/api/build",
        serde_json::json!({ "pob": sample_code() }),
    ))
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    if std::env::var("POR_DUMP_JSON").is_ok() {
        println!("{}", serde_json::to_string_pretty(&json).unwrap());
    }

    let gear = json["gear"].as_array().unwrap();
    let slot = |name: &str| {
        gear.iter()
            .find(|g| g["slot"] == name)
            .unwrap_or_else(|| panic!("{name} missing"))
    };

    // Canonical order: weapon first.
    assert_eq!(gear[0]["slot"], "Weapon 1");
    assert_eq!(
        slot("Weapon 1")["item"]["art"]["matched_name"],
        "Dualstring Bow"
    );
    assert_eq!(slot("Amulet")["item"]["art"]["source"], "unique");
    assert!(
        slot("Amulet")["item"]["art"]["art"]
            .as_str()
            .unwrap()
            .ends_with("Astramentis")
    );
    // Socketed jewel shows up too.
    assert!(
        gear.iter()
            .any(|g| g["slot"].as_str().unwrap().starts_with("Jewel"))
    );

    let gems = json["skills"][0]["gems"].as_array().unwrap();
    assert_eq!(gems[0]["name"], "Lightning Arrow");
    assert!(gems[0]["icon"]["art"].is_string());
    assert_eq!(json["image_base_url"], "/img");
    assert!(json["report"]["offence"]["main_skill_name"].is_string());
}

#[tokio::test]
async fn sim_endpoint_returns_item_art() {
    let item = "Item Class: Rings\nRarity: Rare\nDoom Knuckle\nGold Ring\n--------\n+80 to maximum Life\n+40% to Fire Resistance";
    let (status, json) = call(post(
        "/api/sim",
        serde_json::json!({ "pob": sample_code(), "item_text": item, "slot": "Ring 2" }),
    ))
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["sim"]["slot"], "Ring 2");
    assert_eq!(json["item"]["art"]["matched_name"], "Gold Ring");
}

#[tokio::test]
async fn sample_endpoint_round_trips() {
    let (status, json) = call(Request::get("/api/sample").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(post(
        "/api/build",
        serde_json::json!({ "pob": json["pob"] }),
    ))
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn bad_input_is_a_json_400() {
    let (status, json) = call(post(
        "/api/build",
        serde_json::json!({ "pob": "https://example.com/x" }),
    ))
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(json["error"].is_string());
}

#[tokio::test]
async fn art_search_and_lookup() {
    let (status, json) = call(
        Request::get("/api/art/search?q=astram")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json[0]["matched_name"], "Astramentis");

    let (status, json) = call(
        Request::get("/api/art/lookup?name=Fireball")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["source"], "gem");

    let (status, _) = call(
        Request::get("/api/art/lookup?name=Definitely%20Not%20An%20Item")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn image_route_rejects_traversal_and_bad_extensions() {
    for uri in [
        "/img/Art/../../etc/passwd.png",
        "/img/etc/passwd.png",
        "/img/Art/2DItems/x.exe",
    ] {
        let resp = router(state())
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}
