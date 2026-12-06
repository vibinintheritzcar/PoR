//! `por-web`: HTTP JSON API + web UI on top of the PoR engine.
//!
//! The engine (`por-engine`) is the single source of truth; this crate only adapts it
//! to HTTP. The Discord bot and the web UI therefore always agree on every number and
//! every item image.
//!
//! Routes:
//! - `GET  /`                      — web UI
//! - `GET  /api/health`            — liveness + data versions
//! - `GET  /api/sample`            — a demo PoB2 code
//! - `POST /api/build`             — `{ "pob": "<url or code>" }` → report, audit, gear, skills
//! - `POST /api/sim`               — `{ "pob", "item_text", "slot"? }` → before/after deltas
//! - `POST /api/compare`           — `{ "left", "right" }` → side-by-side diff
//! - `GET  /api/art/search?q=&limit=` — item/unique/gem art autocomplete
//! - `GET  /api/art/lookup?name=&base=&unique=` — resolve one item's art
//! - `GET  /img/{*path}`           — cached proxy for RePoE art (`Art/.../Foo.webp`)

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use por_data::{ArtRef, GameData, ImageCache, ItemArtQuery};
use por_engine::{
    AuditReport, BuildComparison, BuildEngine, BuildReport, GearSlot, ItemView, SimResult,
    SkillGroupView, audit_build_with_data, compare_builds, equipped_gear, item_view,
    simulate_item_upgrade, skill_groups,
};
use por_pob::{BuildDocument, load_build, parse_item_text};
use serde::{Deserialize, Serialize};

const INDEX_HTML: &str = include_str!("../static/index.html");
/// Small demo build (PoB2 XML) served by `/api/sample` for the "Try sample" button.
pub const SAMPLE_BUILD_XML: &str = include_str!("../static/sample_build.xml");

#[derive(Clone)]
pub struct AppState {
    pub data: Arc<GameData>,
    pub images: ImageCache,
    /// Base URL the UI should use for images: `/img` (proxied + cached) or a CDN/RePoE URL.
    pub image_base_url: String,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/sample", get(sample))
        .route("/api/build", post(build))
        .route("/api/sim", post(sim))
        .route("/api/compare", post(compare))
        .route("/api/art/search", get(art_search))
        .route("/api/art/lookup", get(art_lookup))
        .route("/img/{*path}", get(image))
        .with_state(state)
}

// ---------- errors ----------

pub struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

fn bad_request(e: impl std::fmt::Display) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, e.to_string())
}

type ApiResult<T> = Result<Json<T>, ApiError>;

async fn load(pob: &str) -> Result<BuildDocument, ApiError> {
    if pob.trim().is_empty() {
        return Err(bad_request("missing PoB link or code"));
    }
    load_build(pob).await.map_err(bad_request)
}

// ---------- handlers ----------

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

#[derive(Serialize)]
struct Health {
    ok: bool,
    art_version: String,
    art_bases: usize,
    art_uniques: usize,
    art_gems: usize,
    passive_nodes: usize,
    image_base_url: String,
}

async fn health(State(st): State<AppState>) -> Json<Health> {
    Json(Health {
        ok: true,
        art_version: st.data.art.version.clone(),
        art_bases: st.data.art.bases.len(),
        art_uniques: st.data.art.uniques.len(),
        art_gems: st.data.art.gems.len(),
        passive_nodes: st.data.tree.nodes.len(),
        image_base_url: st.image_base_url.clone(),
    })
}

async fn sample() -> ApiResult<serde_json::Value> {
    let pob = por_pob::encode_pob_code(SAMPLE_BUILD_XML)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "pob": pob })))
}

#[derive(Deserialize)]
pub struct BuildRequest {
    pub pob: String,
}

#[derive(Serialize)]
pub struct BuildResponse {
    pub report: BuildReport,
    pub audit: AuditReport,
    pub gear: Vec<GearSlot>,
    pub skills: Vec<SkillGroupView>,
    pub image_base_url: String,
}

/// Evaluate a document into the full response (pure; used by handlers and tests).
pub fn evaluate(st: &AppState, doc: &BuildDocument) -> BuildResponse {
    let report = BuildEngine::new(&st.data).evaluate(doc);
    let audit = audit_build_with_data(doc, &report, Some(&st.data));
    BuildResponse {
        gear: equipped_gear(doc, &st.data),
        skills: skill_groups(doc, &st.data),
        report,
        audit,
        image_base_url: st.image_base_url.clone(),
    }
}

async fn build(
    State(st): State<AppState>,
    Json(req): Json<BuildRequest>,
) -> ApiResult<BuildResponse> {
    let doc = load(&req.pob).await?;
    Ok(Json(evaluate(&st, &doc)))
}

#[derive(Deserialize)]
pub struct SimRequest {
    pub pob: String,
    pub item_text: String,
    #[serde(default)]
    pub slot: Option<String>,
}

#[derive(Serialize)]
pub struct SimResponse {
    pub sim: SimResult,
    pub item: ItemView,
    pub image_base_url: String,
}

async fn sim(State(st): State<AppState>, Json(req): Json<SimRequest>) -> ApiResult<SimResponse> {
    let doc = load(&req.pob).await?;
    let slot = req.slot.as_deref().filter(|s| !s.trim().is_empty());
    let sim = simulate_item_upgrade(&doc, &st.data, &req.item_text, slot).map_err(bad_request)?;
    let item = item_view(&st.data.art, &parse_item_text(&req.item_text));
    Ok(Json(SimResponse {
        sim,
        item,
        image_base_url: st.image_base_url.clone(),
    }))
}

#[derive(Deserialize)]
pub struct CompareRequest {
    pub left: String,
    pub right: String,
}

async fn compare(
    State(st): State<AppState>,
    Json(req): Json<CompareRequest>,
) -> ApiResult<BuildComparison> {
    let (l, r) = tokio::try_join!(load(&req.left), load(&req.right))?;
    Ok(Json(compare_builds(&l, &r, &st.data)))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
    #[serde(default)]
    limit: Option<usize>,
}

async fn art_search(State(st): State<AppState>, Query(q): Query<SearchQuery>) -> Json<Vec<ArtRef>> {
    Json(st.data.art.search(&q.q, q.limit.unwrap_or(20).min(100)))
}

#[derive(Deserialize)]
struct LookupQuery {
    name: String,
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    unique: Option<bool>,
}

async fn art_lookup(State(st): State<AppState>, Query(q): Query<LookupQuery>) -> ApiResult<ArtRef> {
    let art = &st.data.art;
    let found = match &q.base {
        Some(base) => art.resolve(ItemArtQuery {
            name: &q.name,
            base_type: base,
            is_unique: q.unique.unwrap_or(false),
        }),
        None => art.resolve_name(&q.name).or_else(|| art.gem_icon(&q.name)),
    };
    found
        .map(Json)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("no art for '{}'", q.name)))
}

async fn image(State(st): State<AppState>, Path(path): Path<String>) -> Response {
    let Some(format) = path
        .rsplit_once('.')
        .and_then(|(_, ext)| por_data::ImageFormat::from_extension(ext))
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match st.images.get(&path).await {
        Ok(Some(bytes)) => (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(format.mime()),
                ),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=604800, immutable"),
                ),
            ],
            bytes,
        )
            .into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => {
            tracing::warn!(%err, %path, "image fetch failed");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}
