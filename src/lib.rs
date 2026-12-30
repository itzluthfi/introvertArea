use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Json, Router,
};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::RwLock;
use tower_http::{
    compression::CompressionLayer,
    cors::{Any, CorsLayer},
};

const SANKA_BASE: &str = "https://www.sankavollerei.web.id";
const SHINIGAMI_BASE: &str = "https://api.shinigami.io";
const SHINIGAMI_ORIGIN: &str = "https://s2.shinigami.mx";
const SHINIGAMI_REFERER: &str = "https://s2.shinigami.mx/";
const LK21_BASE: &str = "https://tv14.lk21official.cc";
const ND_BASE: &str = "https://tv1.nontondrama.vip";
const LK21_ARTALK_BASE: &str = "https://social.santai.lol";
const DRAMABOX_BASE: &str = "https://www.dramaboxdb.com";
const DRAMABOX_UA: &str = "okhttp/4.10.0";
const NOVEL_BASE: &str = "https://novelringan.com";

async fn dramabox_build_id(state: &AppState) -> Result<String, (StatusCode, String)> {
    let url = format!("{DRAMABOX_BASE}/in/");
    let (html, _) = fetch_html_cached(state, &url, &format!("{DRAMABOX_BASE}/"), Duration::from_secs(1800)).await?;
    let re = Regex::new(r#"_next/static/([^/"']+)/_buildManifest\.js"#)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    re.captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| (StatusCode::BAD_GATEWAY, "dramabox buildId not found".to_string()))
}

async fn dramabox_next_props(
    state: &AppState,
    segments: &[&str],
    query: &str,
    ttl: Duration,
) -> Result<(Value, bool), (StatusCode, String)> {
    let build_id = dramabox_build_id(state).await?;
    let suffix = if segments.is_empty() {
        String::new()
    } else {
        format!("/{}", segments.join("/"))
    };
    let mut path = format!("/_next/data/{build_id}/in{suffix}.json");
    if !query.is_empty() {
        path.push('?');
        path.push_str(query);
    }

    for _ in 0..3 {
        let url = format!("{DRAMABOX_BASE}{path}");
        let (json, cached) = fetch_json_cached(state, &url, false, ttl).await?;
        let props = json.get("pageProps").cloned().unwrap_or_else(|| json!({}));
        if let Some(redir) = props.get("__N_REDIRECT").and_then(|v| v.as_str()) {
            let re = Regex::new(r"^/(?:en|in|th|vi|id|ja|ko|es|pt|fr|de|tr|pl|ar|tl)/?").ok();
            let stripped = re
                .as_ref()
                .map(|r| r.replace(redir, "/").into_owned())
                .unwrap_or_else(|| redir.to_string());
            let clean = stripped.trim_matches('/');
            path = if clean.is_empty() {
                format!("/_next/data/{build_id}/in.json")
            } else {
                format!("/_next/data/{build_id}/in/{clean}.json")
            };
            continue;
        }
        return Ok((props, cached));
    }
    Err((StatusCode::BAD_GATEWAY, "dramabox redirect loop".to_string()))
}

fn normalize_dramabox_book(item: &Value) -> Value {
    let book_id = item.get("bookId").cloned().unwrap_or(Value::Null);
    let cover = item.get("cover").or_else(|| item.get("coverWap")).cloned().unwrap_or(Value::Null);
    let cover_wap = item.get("coverWap").or_else(|| item.get("cover")).cloned().unwrap_or(Value::Null);
    let play_count = item
        .get("viewCount")
        .or_else(|| item.get("clickNum"))
        .or_else(|| item.get("followCount"))
        .cloned()
        .unwrap_or(Value::Null);
    json!({
        "id": book_id,
        "bookId": book_id,
        "bookName": item.get("bookName").cloned().unwrap_or(Value::Null),
        "cover": cover,
        "coverWap": cover_wap,
        "introduction": item.get("introduction").cloned().unwrap_or(Value::Null),
        "chapterCount": item.get("chapterCount").cloned().unwrap_or(Value::Null),
        "playCount": play_count,
        "status": if item.get("status").and_then(|s| s.as_i64()) == Some(1) { "completed" } else { "ongoing" },
        "ratings": item.get("ratings").cloned().unwrap_or(Value::Null),
        "author": item.get("author").cloned().unwrap_or(Value::Null)
    })
}

async fn api_drama_home(State(state): State<Arc<AppState>>) -> Response {
    match dramabox_next_props(&state, &[], "", LIST_TTL).await {
        Ok((pp, hit)) => {
            let big: Vec<Value> = pp
                .get("bigList")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().map(normalize_dramabox_book).collect())
                .unwrap_or_default();
            let small: Vec<Value> = pp
                .get("smallData")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|s| {
                            let items: Vec<Value> = s
                                .get("items")
                                .and_then(|i| i.as_array())
                                .map(|a| a.iter().map(normalize_dramabox_book).collect())
                                .unwrap_or_default();
                            json!({
                                "id": s.get("id").cloned().unwrap_or(Value::Null),
                                "name": s.get("name").cloned().unwrap_or(Value::Null),
                                "style": s.get("style").cloned().unwrap_or(Value::Null),
                                "items": items
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            ok_cached_json(json!({ "success": true, "data": { "bigList": big, "smallData": small } }), hit, 180)
        }
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_drama_search(
    State(state): State<Arc<AppState>>,
    Query(q): Query<SankaSearchQuery>,
) -> Response {
    let kw = q.q.trim();
    if kw.is_empty() {
        return ok_cached_json(json!({ "success": true, "data": { "books": [] } }), true, 60);
    }
    let query = format!("searchValue={}", pct_encode(kw));
    match dramabox_next_props(&state, &["search"], &query, LIST_TTL).await {
        Ok((pp, hit)) => {
            let books: Vec<Value> = pp
                .get("bookList")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().map(normalize_dramabox_book).collect())
                .unwrap_or_default();
            ok_cached_json(json!({ "success": true, "data": { "books": books } }), hit, 120)
        }
        Err((s, m)) => json_error(s, m),
    }
}

async fn fetch_dramabox_info(state: &AppState, id: &str) -> Result<(Value, bool), (StatusCode, String)> {
    let (pp, hit) = dramabox_next_props(state, &["movie", id], "", DETAIL_TTL).await?;
    let Some(book_info) = pp.get("bookInfo") else {
        return Err((StatusCode::NOT_FOUND, "Drama not found".to_string()));
    };
    let chapters: Vec<Value> = pp
        .get("chapterList")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|c| {
                    let unlock = c.get("unlock").and_then(|v| v.as_bool()).unwrap_or(false);
                    json!({
                        "id": c.get("id").cloned().unwrap_or(Value::Null),
                        "chapterId": c.get("id").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default(),
                        "index": c.get("index").cloned().unwrap_or(Value::Null),
                        "indexStr": c.get("indexStr").cloned().unwrap_or(Value::Null),
                        "name": c.get("name").cloned().unwrap_or(Value::Null),
                        "chapterName": c.get("name").cloned().unwrap_or(Value::Null),
                        "unlock": unlock,
                        "isLocked": !unlock,
                        "duration": c.get("duration").cloned().unwrap_or(Value::Null),
                        "cover": c.get("cover").cloned().unwrap_or(Value::Null),
                        "mp4": c.get("mp4").cloned().unwrap_or(Value::Null),
                        "m3u8Url": c.get("m3u8Url").cloned().unwrap_or(Value::Null)
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((json!({ "book": normalize_dramabox_book(book_info), "info": normalize_dramabox_book(book_info), "chapters": chapters }), hit))
}

async fn api_drama_info(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    match fetch_dramabox_info(&state, &pct_encode(&id)).await {
        Ok((data, hit)) => ok_cached_json(json!({ "success": true, "data": data }), hit, 300),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_drama_stream(
    State(state): State<Arc<AppState>>,
    Path((id, ep)): Path<(String, u32)>,
) -> Response {
    match fetch_dramabox_info(&state, &pct_encode(&id)).await {
        Ok((data, hit)) => {
            let ep_str = ep.to_string();
            let ch = data
                .get("chapters")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter().find(|c| {
                        c.get("index").and_then(|i| i.as_u64()) == Some(ep as u64)
                            || c.get("chapterId").and_then(|s| s.as_str()) == Some(ep_str.as_str())
                    })
                })
                .cloned();
            match ch {
                Some(chapter) => ok_cached_json(
                    json!({
                        "success": true,
                        "data": {
                            "chapter": chapter,
                            "mp4": chapter.get("mp4").cloned().unwrap_or(Value::Null),
                            "m3u8Url": chapter.get("m3u8Url").cloned().unwrap_or(Value::Null),
                            "unlock": chapter.get("unlock").cloned().unwrap_or(Value::Bool(false))
                        }
                    }),
                    hit,
                    120,
                ),
                None => json_error(StatusCode::NOT_FOUND, format!("Episode {ep} not found")),
            }
        }
        Err((s, m)) => json_error(s, m),
    }
}
const DEFAULT_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36";

const LIST_TTL: Duration = Duration::from_secs(180);
const DETAIL_TTL: Duration = Duration::from_secs(900);

#[derive(Clone, Default, Serialize, Deserialize)]
struct EventEntry {
    ts: u64,
    event: String,
    source: String,
    title: String,
    detail: String,
}

#[derive(Default, Serialize, Deserialize)]
struct AnalyticsStore {
    page_views: u64,
    visitors: HashSet<String>,
    clicks_by_title: HashMap<String, u64>,
    watches_by_title: HashMap<String, u64>,
    searches: HashMap<String, u64>,
    recent: VecDeque<EventEntry>,
}

#[derive(Deserialize)]
struct TrackPayload {
    event: String,
    #[serde(default)]
    visitor_id: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    detail: String,
}

const ANALYTICS_FILE: &str = "analytics.json";

fn analytics_path() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("INTROVERT_DATA_DIR") {
        let p = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&p);
        return p.join(ANALYTICS_FILE);
    }
    std::path::PathBuf::from(ANALYTICS_FILE)
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_analytics() -> AnalyticsStore {
    std::fs::read_to_string(analytics_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn top_n(map: &HashMap<String, u64>, n: usize) -> Vec<Value> {
    let mut items: Vec<(&String, &u64)> = map.iter().collect();
    items.sort_by(|a, b| b.1.cmp(a.1));
    items
        .into_iter()
        .take(n)
        .map(|(k, v)| json!({ "key": k, "count": v }))
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopConfig {
    pub notch_enabled: bool,
    pub notch_pos: String,
    pub close_to_tray: bool,
    pub pet_enabled: bool,
    pub pet_variant: String,
    pub native_toast: bool,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            notch_enabled: true,
            notch_pos: "right".to_string(),
            close_to_tray: true,
            pet_enabled: true,
            pet_variant: "obsidian".to_string(),
            native_toast: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct DesktopAction {
    pub action: String,
    pub route: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
}

#[derive(Clone, Debug)]
pub enum DesktopEvent {
    ConfigChanged(DesktopConfig),
    Action(DesktopAction),
}

fn desktop_config_path() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("INTROVERT_DATA_DIR") {
        let p = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&p);
        return p.join("desktop_config.json");
    }
    std::path::PathBuf::from("desktop_config.json")
}

pub fn load_desktop_config() -> DesktopConfig {
    std::fs::read_to_string(desktop_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_desktop_config_file(cfg: &DesktopConfig) {
    if let Ok(raw) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(desktop_config_path(), raw);
    }
}

#[derive(Clone)]
struct AppState {
    http: Client,
    cache: Arc<RwLock<HashMap<String, (Instant, Value)>>>,
    analytics: Arc<RwLock<AnalyticsStore>>,
    desktop_cfg: Arc<RwLock<DesktopConfig>>,
    desktop_tx: Option<tokio::sync::mpsc::UnboundedSender<DesktopEvent>>,
}

#[derive(Deserialize)]
struct PageQuery {
    page: Option<u32>,
    sort: Option<String>,
    category: Option<String>,
    genre: Option<String>,
    country: Option<String>,
    year: Option<String>,
}

#[derive(Deserialize)]
struct DmQuery {
    q: Option<String>,
    page: Option<u32>,
    sort: Option<String>,
    longer_than: Option<u32>,
}

#[derive(Deserialize)]
struct DmHlsQuery {
    url: String,
}

#[derive(Deserialize)]
struct Lk21CommentsQuery {
    slug: String,
    limit: Option<u32>,
    offset: Option<u32>,
    sort: Option<String>,
}

#[derive(Deserialize)]
struct ShinigamiQuery {
    limit: Option<u32>,
    offset: Option<u32>,
    q: Option<String>,
    sort: Option<String>,
    format: Option<String>,
    genre: Option<String>,
    status: Option<String>,
}

#[derive(Deserialize)]
struct ImgQuery {
    url: String,
}

#[derive(Deserialize)]
struct VideoQuery {
    url: String,
}

#[derive(Deserialize)]
struct CommentsQuery {
    page_key: String,
    limit: Option<u32>,
    offset: Option<u32>,
    sort: Option<String>,
}

#[derive(Deserialize)]
struct SankaSearchQuery {
    q: String,
}

async fn index_html() -> Response {
    let mut resp = Html(include_str!("../static/index.html")).into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );
    resp
}

fn json_error(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn pct_encode(input: &str) -> String {
    input.bytes().fold(String::new(), |mut acc, b| {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            acc.push(b as char);
        } else {
            acc.push_str(&format!("%{b:02X}"));
        }
        acc
    })
}

async fn fetch_json_cached(
    state: &AppState,
    url: &str,
    shinigami: bool,
    ttl: Duration,
) -> Result<(Value, bool), (StatusCode, String)> {
    {
        let map = state.cache.read().await;
        if let Some((expires_at, val)) = map.get(url) {
            if Instant::now() < *expires_at {
                return Ok((val.clone(), true));
            }
        }
    }

    let mut req = state
        .http
        .get(url)
        .header(header::USER_AGENT, if url.contains("dramaboxdb.com") { DRAMABOX_UA } else { DEFAULT_UA })
        .header(header::ACCEPT, "application/json");
    if shinigami {
        req = req
            .header(header::ORIGIN, SHINIGAMI_ORIGIN)
            .header(header::REFERER, SHINIGAMI_REFERER);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("upstream request failed: {e}")))?;

    let status = resp.status();
    if !status.is_success() {
        return Err((
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
            format!("upstream returned HTTP {}", status.as_u16()),
        ));
    }

    let val = resp
        .json::<Value>()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("invalid json from upstream: {e}")))?;

    {
        let mut map = state.cache.write().await;
        if map.len() > 250 {
            let now = Instant::now();
            map.retain(|_, (exp, _)| *exp > now);
        }
        map.insert(url.to_string(), (Instant::now() + ttl, val.clone()));
    }

    Ok((val, false))
}

fn ok_cached_json(val: Value, cached: bool, max_age: u32) -> Response {
    let mut resp = Json(val).into_response();
    resp.headers_mut().insert(
        header::HeaderName::from_static("x-cache"),
        HeaderValue::from_static(if cached { "HIT" } else { "MISS" }),
    );
    if let Ok(hv) = HeaderValue::from_str(&format!("public, max-age={max_age}")) {
        resp.headers_mut().insert(header::CACHE_CONTROL, hv);
    }
    resp
}

async fn api_track(
    State(state): State<Arc<AppState>>,
    Json(p): Json<TrackPayload>,
) -> StatusCode {
    let should_save;
    let snapshot_json;
    {
        let mut a = state.analytics.write().await;
        if !p.visitor_id.is_empty() && a.visitors.len() < 50_000 {
            a.visitors.insert(p.visitor_id.chars().take(48).collect());
        }
        let label = if p.source.is_empty() {
            p.title.clone()
        } else {
            format!("[{}] {}", p.source, p.title)
        };
        match p.event.as_str() {
            "page_view" => a.page_views += 1,
            "click" if !p.title.is_empty() => {
                *a.clicks_by_title.entry(label).or_insert(0) += 1;
            }
            "watch" | "read" if !p.title.is_empty() => {
                *a.watches_by_title.entry(label).or_insert(0) += 1;
            }
            "search" if !p.title.trim().is_empty() => {
                *a.searches.entry(p.title.trim().to_lowercase()).or_insert(0) += 1;
            }
            _ => {}
        }
        if p.event != "page_view" {
            a.recent.push_front(EventEntry {
                ts: now_unix(),
                event: p.event.chars().take(16).collect(),
                source: p.source.chars().take(24).collect(),
                title: p.title.chars().take(120).collect(),
                detail: p.detail.chars().take(48).collect(),
            });
            while a.recent.len() > 80 {
                a.recent.pop_back();
            }
        }
        should_save = a.page_views % 5 == 0 || p.event != "page_view";
        snapshot_json = if should_save {
            serde_json::to_string(&*a).ok()
        } else {
            None
        };
    }
    if let Some(data) = snapshot_json {
        tokio::task::spawn_blocking(move || {
            let _ = std::fs::write(analytics_path(), data);
        });
    }
    StatusCode::NO_CONTENT
}

async fn api_analytics(State(state): State<Arc<AppState>>) -> Json<Value> {
    let a = state.analytics.read().await;
    Json(json!({
        "page_views": a.page_views,
        "unique_visitors": a.visitors.len(),
        "top_clicks": top_n(&a.clicks_by_title, 10),
        "top_consumed": top_n(&a.watches_by_title, 10),
        "top_searches": top_n(&a.searches, 10),
        "recent": a.recent.iter().take(25).collect::<Vec<_>>()
    }))
}

async fn api_sources() -> Json<Value> {
    Json(json!({
        "live": [
            { "id": "otakudesu", "category": "anime", "name": "Otakudesu (Sanka)", "base": format!("{SANKA_BASE}/anime"), "status": "online" },
            { "id": "samehadaku", "category": "anime", "name": "Samehadaku (Sanka)", "base": format!("{SANKA_BASE}/anime/samehadaku"), "status": "online" },
            { "id": "donghua", "category": "donghua", "name": "Donghua / Anichin (Sanka)", "base": format!("{SANKA_BASE}/anime/donghua"), "status": "online" },
            { "id": "shinigami", "category": "komik", "name": "Shinigami API", "base": SHINIGAMI_BASE, "status": "online" },
            { "id": "lk21", "category": "film", "name": "LK21 Film (Direct Scrape)", "base": LK21_BASE, "status": "online" },
            { "id": "nontondrama", "category": "series", "name": "NontonDrama Series", "base": ND_BASE, "status": "online" },
            { "id": "dramabox", "category": "drama", "name": "DramaBox (Direct MP4)", "base": DRAMABOX_BASE, "status": "online" },
            { "id": "dailymotion", "category": "drama", "name": "Dailymotion (Gratis Full HLS)", "base": "https://api.dailymotion.com", "status": "online" },
            { "id": "novelringan", "category": "novel", "name": "NovelRingan (LN/WN Indo)", "base": NOVEL_BASE, "status": "online" }
        ],
        "film_repos_to_connect": [
            { "name": "annurdien/IDLIX-API", "stack": "Node.js / Puppeteer", "note": "Film & series Sub Indo + Cloudflare bypass" },
            { "name": "KenXinDev/lk21-unofficial-api", "stack": "Node.js / Express", "note": "LK21 & NontonDrama unofficial API" },
            { "name": "febriadj/lk21-api", "stack": "Node.js", "note": "LK21 & NontonDrama Sub Indo" },
            { "name": "sandrocods/IdlixAPI", "stack": "Python / Flask", "note": "Scraper IDLIX dengan caching" },
            { "name": "ZeroneDoo/zeronewatch-api", "stack": "REST API", "note": "Multi-source komik, drakor, dan anime" }
        ]
    }))
}

async fn fetch_html_cached(
    state: &AppState,
    url: &str,
    referer: &str,
    ttl: Duration,
) -> Result<(String, bool), (StatusCode, String)> {
    let cache_key = format!("html:{url}");
    {
        let map = state.cache.read().await;
        if let Some((expires_at, val)) = map.get(&cache_key) {
            if Instant::now() < *expires_at {
                if let Some(s) = val.as_str() {
                    return Ok((s.to_string(), true));
                }
            }
        }
    }

    let resp = state
        .http
        .get(url)
        .header(header::USER_AGENT, if url.contains("dramaboxdb.com") { DRAMABOX_UA } else { DEFAULT_UA })
        .header(header::REFERER, referer)
        .send()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("upstream html failed: {e}")))?;

    let status = resp.status();
    if !status.is_success() {
        return Err((
            StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
            format!("upstream returned HTTP {}", status.as_u16()),
        ));
    }

    let text = resp
        .text()
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("html read failed: {e}")))?;

    {
        let mut map = state.cache.write().await;
        if map.len() > 250 {
            let now = Instant::now();
            map.retain(|_, (exp, _)| *exp > now);
        }
        map.insert(cache_key, (Instant::now() + ttl, Value::String(text.clone())));
    }

    Ok((text, false))
}

fn parse_lk21_cards(html: &str) -> Vec<Value> {
    let re_card = Regex::new(
        r#"itemtype="https://schema\.org/Movie">[\s\S]*?href="/([a-zA-Z0-9\-]+)"[\s\S]*?alt="([^"]+)"[\s\S]*?src="(https?://[^"]+)"#,
    )
    .ok();
    let re_rating = Regex::new(r#"itemprop="ratingValue">([^<]+)<"#).ok();
    let re_year = Regex::new(r#"itemprop="datePublished">(\d{4})<"#).ok();
    let re_quality = Regex::new(r#"class="label label-[^"]+">([^<]+)<"#).ok();
    let re_genre = Regex::new(r#"itemprop="genre" content="([^"]+)""#).ok();

    let mut items: Vec<Value> = Vec::new();
    let mut seen = HashSet::new();
    for chunk in html.split(r#"itemtype="https://schema.org/Movie">"#).skip(1) {
        let mut end = chunk.len().min(2200);
        while end > 0 && !chunk.is_char_boundary(end) {
            end -= 1;
        }
        let full = format!(r#"itemtype="https://schema.org/Movie">{}"#, &chunk[..end]);
        let Some(ref re) = re_card else { break };
        let Some(c) = re.captures(&full) else { continue };
        let slug = c.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        if slug.is_empty() || !seen.insert(slug.clone()) {
            continue;
        }
        let title = html_unescape_basic(c.get(2).map(|m| m.as_str()).unwrap_or(&slug));
        let poster = c.get(3).map(|m| m.as_str()).unwrap_or("").to_string();
        let rating = re_rating.as_ref().and_then(|r| r.captures(&full)).and_then(|m| m.get(1)).map(|m| m.as_str()).unwrap_or("");
        let year = re_year.as_ref().and_then(|r| r.captures(&full)).and_then(|m| m.get(1)).map(|m| m.as_str()).unwrap_or("");
        let quality = re_quality.as_ref().and_then(|r| r.captures(&full)).and_then(|m| m.get(1)).map(|m| m.as_str()).unwrap_or("HD");
        let genre = re_genre.as_ref().and_then(|r| r.captures(&full)).and_then(|m| m.get(1)).map(|m| m.as_str()).unwrap_or("");
        items.push(json!({ "slug": slug, "title": title, "poster": poster, "rating": rating, "year": year, "quality": quality, "genre": genre }));
    }
    items
}

fn parse_videonode_servers(html: &str) -> Vec<Value> {
    let mut servers: Vec<Value> = Vec::new();
    let mut seen = HashSet::new();
    if let Ok(re) = Regex::new(r#"https?://videonode\.de/iframe3/([a-zA-Z0-9_\-]+)/([a-zA-Z0-9_\-]+)"#) {
        for c in re.captures_iter(html) {
            let full_url = c.get(0).map(|m| m.as_str()).unwrap_or("").to_string();
            let name = c.get(1).map(|m| m.as_str()).unwrap_or("Server").to_uppercase();
            if seen.insert(full_url.clone()) {
                servers.push(json!({ "name": name, "url": full_url }));
            }
        }
    }
    servers.sort_by_key(|s| match s.get("name").and_then(|v| v.as_str()).unwrap_or("") {
        "CAST" => 0,
        "HYDRAX" => 1,
        "P2P" => 3,
        _ => 2,
    });
    servers
}

async fn api_lk21_list(State(state): State<Arc<AppState>>, Query(q): Query<PageQuery>) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let route = if let Some(ref g) = q.genre.as_deref().filter(|s| !s.is_empty() && *s != "all") {
        format!("genre/{}", pct_encode(g))
    } else if let Some(ref c) = q.country.as_deref().filter(|s| !s.is_empty() && *s != "all") {
        format!("country/{}", pct_encode(c))
    } else if let Some(ref y) = q.year.as_deref().filter(|s| !s.is_empty() && *s != "all") {
        format!("year/{}", pct_encode(y))
    } else {
        match q.sort.as_deref().unwrap_or("latest") {
            "populer" => "populer".to_string(),
            "rating" => "rating".to_string(),
            "most-commented" => "most-commented".to_string(),
            "release" => "release".to_string(),
            _ => "latest".to_string(),
        }
    };
    let url = format!("{LK21_BASE}/{route}/page/{page}");
    let (html, hit) = match fetch_html_cached(&state, &url, &format!("{LK21_BASE}/"), LIST_TTL).await {
        Ok(x) => x,
        Err((s, m)) => return json_error(s, m),
    };
    ok_cached_json(json!({ "page": page, "route": route, "data": parse_lk21_cards(&html) }), hit, 180)
}

async fn api_lk21_search(State(state): State<Arc<AppState>>, Query(q): Query<SankaSearchQuery>) -> Response {
    let kw = q.q.trim();
    if kw.is_empty() {
        return ok_cached_json(json!({ "data": [] }), true, 60);
    }
    let url = format!("https://gudangvape.com/search.php?s={}&page=1", pct_encode(kw));
    let req = state
        .http
        .get(&url)
        .header(header::USER_AGENT, DEFAULT_UA)
        .header(header::ORIGIN, LK21_BASE)
        .header(header::REFERER, format!("{LK21_BASE}/"));
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("lk21 search failed: {e}")),
    };
    let val: Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("lk21 search json failed: {e}")),
    };
    let items: Vec<Value> = val
        .get("data")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .map(|x| {
                    let poster = x.get("poster").and_then(|v| v.as_str()).unwrap_or("");
                    let full_poster = if poster.starts_with("http") {
                        poster.to_string()
                    } else if !poster.is_empty() {
                        format!("https://poster.assetsy.de/wp-content/uploads/{}", poster.trim_start_matches('/'))
                    } else {
                        String::new()
                    };
                    json!({
                        "slug": x.get("slug").and_then(|v| v.as_str()).unwrap_or(""),
                        "title": x.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                        "poster": full_poster,
                        "rating": x.get("rating").map(|v| v.to_string()).unwrap_or_default(),
                        "year": x.get("year").map(|v| v.to_string()).unwrap_or_default(),
                        "quality": x.get("quality").and_then(|v| v.as_str()).unwrap_or(""),
                        "type": x.get("type").and_then(|v| v.as_str()).unwrap_or("movie"),
                        "episode": x.get("episode").cloned().unwrap_or(Value::Null),
                        "season": x.get("season").cloned().unwrap_or(Value::Null),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    ok_cached_json(json!({ "data": items }), false, 120)
}

async fn api_drama_dm(State(state): State<Arc<AppState>>, Query(q): Query<DmQuery>) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let sort = match q.sort.as_deref().unwrap_or("relevance") {
        "visited" => "visited",
        "recent" => "recent",
        _ => "relevance",
    };
    let kw = q.q.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()).unwrap_or("drama china full sub indo");
    let min_len = q.longer_than.unwrap_or(if kw.to_ascii_lowercase().contains("drama") { 25 } else { 0 });
    let len_param = if min_len > 0 { format!("&longer_than={min_len}") } else { String::new() };
    let url = format!(
        "https://api.dailymotion.com/videos?search={}&page={page}&limit=24&sort={sort}{len_param}&fields=id,title,duration,views_total,thumbnail_480_url,embed_url,created_time",
        pct_encode(kw)
    );
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

fn is_allowed_dm_host(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .filter(|u| u.scheme() == "https" || u.scheme() == "http")
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .map(|h| {
            h == "dailymotion.com"
                || h.ends_with(".dailymotion.com")
                || h == "dmcdn.net"
                || h.ends_with(".dmcdn.net")
        })
        .unwrap_or(false)
}

fn rewrite_m3u8_dm(body: &str, base: &reqwest::Url) -> String {
    let uri_re = Regex::new(r#"URI="([^"]+)""#).unwrap();
    let to_proxy = |raw: &str| -> String {
        let trimmed = raw.trim().split('#').next().unwrap_or("");
        let resolved = base
            .join(trimmed)
            .map(|u| u.to_string())
            .unwrap_or_else(|_| trimmed.to_string());
        let clean = resolved.split('#').next().unwrap_or(&resolved);
        format!("/api/drama/dm/hls?url={}", pct_encode(clean))
    };
    let mut out = String::with_capacity(body.len() + 512);
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() {
            out.push('\n');
        } else if t.starts_with('#') {
            let replaced = uri_re.replace_all(line, |caps: &regex::Captures| {
                format!(r#"URI="{}""#, to_proxy(&caps[1]))
            });
            out.push_str(&replaced);
            out.push('\n');
        } else {
            out.push_str(&to_proxy(t));
            out.push('\n');
        }
    }
    out
}

async fn api_drama_dm_info(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let clean_id = id.trim();
    if clean_id.is_empty() || !clean_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return json_error(StatusCode::BAD_REQUEST, "invalid dailymotion id");
    }
    let meta_url = format!("https://www.dailymotion.com/player/metadata/video/{clean_id}");
    let resp = match state
        .http
        .get(&meta_url)
        .header(header::USER_AGENT, DEFAULT_UA)
        .header(header::REFERER, "https://www.dailymotion.com/")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("dm metadata failed: {e}")),
    };
    if !resp.status().is_success() {
        return json_error(StatusCode::BAD_GATEWAY, format!("dm metadata HTTP {}", resp.status().as_u16()));
    }
    let meta: Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("dm metadata parse: {e}")),
    };
    if let Some(err) = meta.get("error").and_then(|v| v.as_object()) {
        let msg = err.get("title").and_then(|v| v.as_str()).unwrap_or("video unavailable");
        return json_error(StatusCode::NOT_FOUND, msg);
    }
    let m3u8 = meta
        .pointer("/qualities/auto/0/url")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let stream_url = if m3u8.is_empty() {
        String::new()
    } else {
        format!("/api/drama/dm/hls?url={}", pct_encode(m3u8))
    };
    let thumb = meta
        .pointer("/thumbnails/720")
        .or_else(|| meta.pointer("/thumbnails/480"))
        .or_else(|| meta.pointer("/thumbnails/360"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let owner = meta
        .pointer("/owner/screenname")
        .or_else(|| meta.pointer("/owner/username"))
        .and_then(|v| v.as_str())
        .unwrap_or("Dailymotion");
    let desc = meta.get("description").and_then(|v| v.as_str()).unwrap_or("");
    let payload = json!({
        "id": clean_id,
        "title": meta.get("title").and_then(|v| v.as_str()).unwrap_or(clean_id),
        "description": desc,
        "duration": meta.get("duration").and_then(|v| v.as_u64()).unwrap_or(0),
        "thumbnail": thumb,
        "owner": owner,
        "stream_url": stream_url,
    });
    ok_cached_json(payload, false, 120)
}

async fn api_drama_dm_hls(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(q): Query<DmHlsQuery>,
) -> Response {
    let target = q.url.trim().split('#').next().unwrap_or("");
    if !is_allowed_dm_host(target) {
        return json_error(StatusCode::FORBIDDEN, "host not allowed");
    }
    // Preserve full master manifest (including separate AUDIO tracks + HD qualities) via IPv4 fallback
    if target.contains("cdndirector.dailymotion.com") {
        let mut master_text = String::new();
        for attempt in 0..4 {
            if let Ok(mr) = state
                .http
                .get(target)
                .header(header::USER_AGENT, DEFAULT_UA)
                .header(header::REFERER, "https://www.dailymotion.com/")
                .send()
                .await
            {
                if mr.status().is_success() {
                    if let Ok(text) = mr.text().await {
                        if text.contains("#EXTM3U") {
                            master_text = text;
                            break;
                        }
                    }
                }
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let url_owned = target.to_string();
                let ua_hdr = format!("User-Agent: {DEFAULT_UA}");
                if let Ok(Ok(out)) = tokio::task::spawn_blocking(move || {
                    std::process::Command::new("curl.exe")
                        .args([
                            "-4", "-s", "--max-time", "10",
                            "-H", &ua_hdr,
                            "-H", "Referer: https://www.dailymotion.com/",
                            &url_owned,
                        ])
                        .creation_flags(0x08000000)
                        .output()
                })
                .await
                {
                    if out.status.success() {
                        let s = String::from_utf8_lossy(&out.stdout).into_owned();
                        if s.contains("#EXTM3U") {
                            master_text = s;
                            break;
                        }
                    }
                }
            }
            if attempt < 3 {
                tokio::time::sleep(Duration::from_millis(160)).await;
            }
        }
        if !master_text.is_empty() {
            if let Ok(base_url) = reqwest::Url::parse(target) {
                let rewritten = rewrite_m3u8_dm(&master_text, &base_url);
                let mut r = (StatusCode::OK, rewritten).into_response();
                r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/vnd.apple.mpegurl"));
                r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
                r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
                return r;
            }
        }
    }
    let mut req = state
        .http
        .get(target)
        .header(header::USER_AGENT, DEFAULT_UA)
        .header(header::REFERER, "https://www.dailymotion.com/");
    if let Some(rng) = headers.get(header::RANGE) {
        req = req.header(header::RANGE, rng.clone());
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("dm hls fetch failed: {e}")),
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    if !resp.status().is_success() {
        return json_error(status, format!("dm hls upstream HTTP {}", resp.status().as_u16()));
    }
    let final_url = resp.url().clone();
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let is_m3u8 = ct.to_ascii_lowercase().contains("mpegurl")
        || final_url.path().to_ascii_lowercase().ends_with(".m3u8");
    if is_m3u8 {
        let text = match resp.text().await {
            Ok(t) => t,
            Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("dm hls read: {e}")),
        };
        let rewritten = rewrite_m3u8_dm(&text, &final_url);
        let mut r = (StatusCode::OK, rewritten).into_response();
        r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/vnd.apple.mpegurl"));
        r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        return r;
    }
    let accept_ranges = resp.headers().get(header::ACCEPT_RANGES).cloned();
    let content_range = resp.headers().get(header::CONTENT_RANGE).cloned();
    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("dm segment read: {e}")),
    };
    let out_ct = if ct.is_empty() {
        if final_url.path().ends_with(".mp4") { "video/mp4" } else { "video/iso.segment" }
    } else {
        ct.as_str()
    };
    let mut r = (status, bytes).into_response();
    if let Ok(hv) = HeaderValue::from_str(out_ct) {
        r.headers_mut().insert(header::CONTENT_TYPE, hv);
    }
    if let Some(ar) = accept_ranges { r.headers_mut().insert(header::ACCEPT_RANGES, ar); }
    if let Some(cr) = content_range { r.headers_mut().insert(header::CONTENT_RANGE, cr); }
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600"));
    r
}

async fn api_lk21_comments(State(state): State<Arc<AppState>>, Query(q): Query<Lk21CommentsQuery>) -> Response {
    let limit = q.limit.unwrap_or(20).min(50);
    let offset = q.offset.unwrap_or(0);
    let sort = if q.sort.as_deref() == Some("vote") { "vote" } else { "date_desc" };
    let page_key = format!("/{}/", q.slug.trim().trim_matches('/'));
    let url = format!(
        "{LK21_ARTALK_BASE}/api/v2/comments?site_name=Lk21&page_key={}&offset={offset}&limit={limit}&sort_by={sort}",
        pct_encode(&page_key)
    );
    match fetch_json_cached(&state, &url, false, Duration::from_secs(60)).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 60),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_nd_list(State(state): State<Arc<AppState>>, Query(q): Query<PageQuery>) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let path = if let Some(ref g) = q.genre.as_deref().filter(|s| !s.is_empty() && *s != "all") {
        format!("genre/{}", pct_encode(g))
    } else if let Some(ref c) = q.country.as_deref().filter(|s| !s.is_empty() && *s != "all") {
        format!("country/{}", pct_encode(c))
    } else if let Some(ref y) = q.year.as_deref().filter(|s| !s.is_empty() && *s != "all") {
        format!("year/{}", pct_encode(y))
    } else {
        match q.category.as_deref().unwrap_or("latest-series") {
            "populer" => "populer".to_string(),
            "rating" => "rating".to_string(),
            "ongoing" => "series/ongoing".to_string(),
            "complete" => "series/complete".to_string(),
            "west" => "series/west".to_string(),
            "asian" => "series/asian".to_string(),
            _ => "latest-series".to_string(),
        }
    };
    let url = format!("{ND_BASE}/{path}/page/{page}");
    let (html, hit) = match fetch_html_cached(&state, &url, &format!("{ND_BASE}/"), LIST_TTL).await {
        Ok(x) => x,
        Err((s, m)) => return json_error(s, m),
    };
    ok_cached_json(json!({ "page": page, "category": path, "data": parse_lk21_cards(&html) }), hit, 180)
}

async fn api_nd_detail(State(state): State<Arc<AppState>>, Path(slug): Path<String>) -> Response {
    let clean = slug.trim_matches('/');
    let url = format!("{ND_BASE}/{}", pct_encode(clean));
    let (html, hit) = match fetch_html_cached(&state, &url, &format!("{ND_BASE}/"), DETAIL_TTL).await {
        Ok(x) => x,
        Err((s, m)) => return json_error(s, m),
    };
    let title = Regex::new(r#"<h1[^>]*>([^<]+)</h1>"#)
        .ok()
        .and_then(|r| r.captures(&html))
        .and_then(|c| c.get(1))
        .map(|m| html_unescape_basic(m.as_str().trim()))
        .unwrap_or_else(|| clean.to_string());
    let poster = Regex::new(r#"property="og:image" content="([^"]+)""#)
        .ok()
        .and_then(|r| r.captures(&html))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    let synopsis = Regex::new(r#"property="og:description" content="([^"]+)""#)
        .ok()
        .and_then(|r| r.captures(&html))
        .and_then(|c| c.get(1))
        .map(|m| html_unescape_basic(m.as_str().trim()))
        .unwrap_or_default();
    let seasons: Value = Regex::new(r#"<script[^>]*id="season-data"[^>]*>([\s\S]*?)</script>"#)
        .ok()
        .and_then(|r| r.captures(&html))
        .and_then(|c| c.get(1))
        .and_then(|m| serde_json::from_str::<Value>(m.as_str().trim()).ok())
        .unwrap_or_else(|| json!({}));
    ok_cached_json(json!({ "slug": clean, "title": title, "poster": poster, "synopsis": synopsis, "seasons": seasons }), hit, 300)
}

async fn api_nd_episode(State(state): State<Arc<AppState>>, Path(slug): Path<String>) -> Response {
    let clean = slug.trim_matches('/');
    let url = format!("{ND_BASE}/{}", pct_encode(clean));
    let (html, hit) = match fetch_html_cached(&state, &url, &format!("{ND_BASE}/"), LIST_TTL).await {
        Ok(x) => x,
        Err((s, m)) => return json_error(s, m),
    };
    ok_cached_json(json!({ "slug": clean, "servers": parse_videonode_servers(&html) }), hit, 180)
}

async fn api_lk21_detail(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Response {
    let url = format!("{LK21_BASE}/{}", pct_encode(slug.trim_matches('/')));
    let (html, hit) = match fetch_html_cached(&state, &url, &format!("{LK21_BASE}/"), DETAIL_TTL).await {
        Ok(x) => x,
        Err((s, m)) => return json_error(s, m),
    };

    let title = Regex::new(r#"<h1[^>]*>([^<]+)</h1>"#)
        .ok()
        .and_then(|r| r.captures(&html))
        .and_then(|c| c.get(1))
        .map(|m| html_unescape_basic(m.as_str().trim()))
        .unwrap_or_else(|| slug.clone());

    let poster = Regex::new(r#"property="og:image" content="([^"]+)""#)
        .ok()
        .and_then(|r| r.captures(&html))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();

    let synopsis = Regex::new(r#"property="og:description" content="([^"]+)""#)
        .ok()
        .and_then(|r| r.captures(&html))
        .and_then(|c| c.get(1))
        .map(|m| html_unescape_basic(m.as_str().trim()))
        .unwrap_or_default();

    let mut servers: Vec<Value> = Vec::new();
    let mut seen = HashSet::new();
    if let Ok(re) = Regex::new(r#"https?://videonode\.de/iframe3/([a-zA-Z0-9_\-]+)/([a-zA-Z0-9_\-]+)"#) {
        for c in re.captures_iter(&html) {
            let full_url = c.get(0).map(|m| m.as_str()).unwrap_or("").to_string();
            let name = c.get(1).map(|m| m.as_str()).unwrap_or("Server").to_uppercase();
            if seen.insert(full_url.clone()) {
                servers.push(json!({ "name": name, "url": full_url }));
            }
        }
    }
    // Prefer CAST & HYDRAX (no frame-ancestors CSP block) ahead of P2P
    servers.sort_by_key(|s| match s.get("name").and_then(|v| v.as_str()).unwrap_or("") {
        "CAST" => 0,
        "HYDRAX" => 1,
        "P2P" => 3,
        _ => 2,
    });

    let is_series_redirect = html.contains("Mengalihkan ke nontondrama");

    ok_cached_json(
        json!({
            "slug": slug,
            "title": title,
            "poster": poster,
            "synopsis": synopsis,
            "is_series_redirect": is_series_redirect,
            "servers": servers
        }),
        hit,
        300,
    )
}

async fn api_otakudesu(State(state): State<Arc<AppState>>) -> Response {
    let url = format!("{SANKA_BASE}/anime/home");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_ongoing(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PageQuery>,
) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let url = format!("{SANKA_BASE}/anime/ongoing-anime?page={page}");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_completed(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PageQuery>,
) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let url = format!("{SANKA_BASE}/anime/complete-anime?page={page}");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_schedule(State(state): State<Arc<AppState>>) -> Response {
    let url = format!("{SANKA_BASE}/anime/schedule");
    match fetch_json_cached(&state, &url, false, DETAIL_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 600),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_samehadaku_completed(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PageQuery>,
) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let url = format!("{SANKA_BASE}/anime/samehadaku/completed?page={page}");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_samehadaku_movies(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PageQuery>,
) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let url = format!("{SANKA_BASE}/anime/samehadaku/movies?page={page}");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_samehadaku_search(
    State(state): State<Arc<AppState>>,
    Query(q): Query<SankaSearchQuery>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/samehadaku/search?q={}", pct_encode(q.q.trim()));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_donghua_ongoing(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PageQuery>,
) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let url = format!("{SANKA_BASE}/anime/donghua/ongoing/{page}");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_donghua_completed(
    State(state): State<Arc<AppState>>,
    Query(q): Query<PageQuery>,
) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let url = format!("{SANKA_BASE}/anime/donghua/completed/{page}");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_donghua_search(
    State(state): State<Arc<AppState>>,
    Query(q): Query<SankaSearchQuery>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/donghua/search/{}", pct_encode(q.q.trim()));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_search(
    State(state): State<Arc<AppState>>,
    Query(q): Query<SankaSearchQuery>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/search/{}", pct_encode(q.q.trim()));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_detail(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/anime/{}", pct_encode(&id));
    match fetch_json_cached(&state, &url, false, DETAIL_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 300),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_episode(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/episode/{}", pct_encode(&id));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_server(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/server/{}", pct_encode(&id));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_genres(State(state): State<Arc<AppState>>) -> Response {
    let url = format!("{SANKA_BASE}/anime/genre");
    match fetch_json_cached(&state, &url, false, DETAIL_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 600),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_otakudesu_by_genre(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/genre/{}", pct_encode(&slug));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_samehadaku_detail(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/samehadaku/anime/{}", pct_encode(&id));
    match fetch_json_cached(&state, &url, false, DETAIL_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 300),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_samehadaku_episode(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/samehadaku/episode/{}", pct_encode(&id));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_samehadaku_server(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/samehadaku/server/{}", pct_encode(&id));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_donghua_episode(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Response {
    let url = format!("{SANKA_BASE}/anime/donghua/episode/{}", pct_encode(&slug));
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_samehadaku(State(state): State<Arc<AppState>>) -> Response {
    let url = format!("{SANKA_BASE}/anime/samehadaku/home");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_donghua(State(state): State<Arc<AppState>>) -> Response {
    let url = format!("{SANKA_BASE}/anime/donghua/home");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_shinigami_hero(State(state): State<Arc<AppState>>) -> Response {
    let url = format!("{SHINIGAMI_BASE}/v1/manga/recommendation/lists/home-hero");
    match fetch_json_cached(&state, &url, true, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 180),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_shinigami_list(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ShinigamiQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(18).min(50);
    let offset = q.offset.unwrap_or(0);
    let sort = q.sort.unwrap_or_else(|| "latest".to_string());
    let mut url = format!(
        "{SHINIGAMI_BASE}/v1/manga/list?limit={limit}&offset={offset}&sort={}",
        pct_encode(&sort)
    );
    if let Some(ref query) = q.q {
        if !query.trim().is_empty() {
            url.push_str(&format!("&q={}", pct_encode(query.trim())));
        }
    }
    if let Some(ref fmt) = q.format {
        if !fmt.trim().is_empty() && fmt != "all" {
            url.push_str(&format!("&format={}", pct_encode(fmt.trim())));
        }
    }
    if let Some(ref genre) = q.genre {
        if !genre.trim().is_empty() && genre != "all" {
            url.push_str(&format!("&genre={}", pct_encode(genre.trim())));
        }
    }
    if let Some(ref st) = q.status {
        if !st.trim().is_empty() && st != "all" {
            url.push_str(&format!("&status={}", pct_encode(st.trim())));
        }
    }
    match fetch_json_cached(&state, &url, true, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_shinigami_detail(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let encoded_id = pct_encode(&id);
    let detail_url = format!("{SHINIGAMI_BASE}/v1/manga/detail/{encoded_id}");
    let detail_res = fetch_json_cached(&state, &detail_url, true, DETAIL_TTL).await;

    let mut all_chapters: Vec<Value> = Vec::new();
    let mut offset: u32 = 0;
    let limit: u32 = 100;
    let mut pages_fetched: u32 = 0;
    while pages_fetched < 12 {
        let ch_url = format!("{SHINIGAMI_BASE}/v1/chapter/{encoded_id}/list?limit={limit}&offset={offset}");
        match fetch_json_cached(&state, &ch_url, true, LIST_TTL).await {
            Ok((v, _)) => {
                let batch = v.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
                let batch_len = batch.len();
                all_chapters.extend(batch);
                let has_next = v.pointer("/meta/has_next").and_then(|b| b.as_bool()).unwrap_or(false);
                if !has_next || batch_len == 0 {
                    break;
                }
                offset += batch_len as u32;
                pages_fetched += 1;
            }
            Err(_) => break,
        }
    }

    match detail_res {
        Ok((detail, hit)) => ok_cached_json(
            json!({
                "detail": detail.get("data").cloned().unwrap_or(detail),
                "chapters": all_chapters
            }),
            hit,
            300,
        ),
        Err((s, m)) => json_error(s, m),
    }
}

async fn fetch_shinigami_authed(
    state: &AppState,
    path: &str,
    headers: &axum::http::HeaderMap,
) -> Response {
    let auth = match headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        Some(v) if !v.trim().is_empty() => {
            let t = v.trim();
            if t.starts_with("Bearer ") {
                t.to_string()
            } else {
                format!("Bearer {t}")
            }
        }
        _ => return json_error(StatusCode::UNAUTHORIZED, "Authorization token required"),
    };

    let url = format!("{SHINIGAMI_BASE}{path}");
    let resp = match state
        .http
        .get(&url)
        .header(header::USER_AGENT, DEFAULT_UA)
        .header(header::ACCEPT, "application/json")
        .header(header::ORIGIN, SHINIGAMI_ORIGIN)
        .header(header::REFERER, SHINIGAMI_REFERER)
        .header(header::AUTHORIZATION, auth)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("shinigami request failed: {e}")),
    };

    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let val = resp.json::<Value>().await.unwrap_or_else(|_| json!({ "error": "invalid json" }));
    (status, Json(val)).into_response()
}

async fn api_shinigami_sync_profile(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    fetch_shinigami_authed(&state, "/v1/user/detail", &headers).await
}

async fn api_shinigami_sync_bookmarks(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    fetch_shinigami_authed(&state, "/v1/bookmark/list?page=1&page_size=100", &headers).await
}

async fn api_shinigami_sync_history(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Response {
    fetch_shinigami_authed(&state, "/v1/history/list?page=1&page_size=100", &headers).await
}

async fn api_shinigami_comments(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CommentsQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(20).min(50);
    let offset = q.offset.unwrap_or(0);
    let sort = if q.sort.as_deref() == Some("vote") { "vote" } else { "date_desc" };
    let url = format!(
        "{SHINIGAMI_BASE}/comment/api/v2/comments?page_key={}&offset={offset}&limit={limit}&sort_by={sort}",
        pct_encode(q.page_key.trim())
    );
    match fetch_json_cached(&state, &url, true, Duration::from_secs(60)).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 60),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_shinigami_chapter(
    State(state): State<Arc<AppState>>,
    Path(chapter_id): Path<String>,
) -> Response {
    let url = format!("{SHINIGAMI_BASE}/v1/chapter/detail/{}", pct_encode(&chapter_id));
    match fetch_json_cached(&state, &url, true, DETAIL_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 600),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_sanka_proxy(
    State(state): State<Arc<AppState>>,
    Path(path): Path<String>,
) -> Response {
    let clean = path.trim_start_matches('/');
    let url = format!("{SANKA_BASE}/{clean}");
    match fetch_json_cached(&state, &url, false, LIST_TTL).await {
        Ok((v, hit)) => ok_cached_json(v, hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

fn decode_word(word: &str, base: usize) -> Option<usize> {
    let mut n = 0usize;
    for ch in word.chars() {
        let d = match ch {
            '0'..='9' => (ch as u8 - b'0') as usize,
            'a'..='z' => (ch as u8 - b'a') as usize + 10,
            'A'..='Z' => (ch as u8 - b'A') as usize + 36,
            _ => return None,
        };
        if d >= base {
            return None;
        }
        n = n.checked_mul(base)?.checked_add(d)?;
    }
    Some(n)
}

fn unpack_dean_edwards(html: &str) -> Option<String> {
    let eval_re = Regex::new(r#"eval\(function\(p,a,c,k,e,d\).*?'([^']+)'\.split\('\|'\)\)"#).ok()?;
    let dict_raw = eval_re.captures(html)?.get(1)?.as_str();
    let items: Vec<&str> = dict_raw.split('|').collect();

    let code_re = Regex::new(r#"\}\('(.*?)',(\d+),(\d+),'"#).ok()?;
    let caps = code_re.captures(html)?;
    let packed_code = caps.get(1)?.as_str();
    let base: usize = caps.get(2)?.as_str().parse().ok()?;

    let word_re = Regex::new(r"\b\w+\b").ok()?;
    let decoded = word_re.replace_all(packed_code, |c: &regex::Captures| {
        let w = &c[0];
        if let Some(idx) = decode_word(w, base) {
            if let Some(val) = items.get(idx) {
                if !val.is_empty() {
                    return (*val).to_string();
                }
            }
        }
        w.to_string()
    });
    Some(decoded.into_owned())
}

fn html_unescape_basic(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

// Ad-free stream extractor (ported from nganime-api video_proxy_controller.go)
async fn api_video_extract(
    State(state): State<Arc<AppState>>,
    Query(q): Query<VideoQuery>,
) -> Response {
    let target = q.url.trim();
    if !(target.starts_with("http://") || target.starts_with("https://")) {
        return json_error(StatusCode::BAD_REQUEST, "invalid video url");
    }

    // 0. Unwrap videonode.de popup wrapper -> clean inner embedUrl via POST /api.php
    if target.contains("videonode.de/iframe3/") {
        if let Ok(re) = Regex::new(r#"videonode\.de/iframe3/([a-zA-Z0-9_\-]+)/([a-zA-Z0-9_\-]+)"#) {
            if let Some(c) = re.captures(target) {
                let host = c.get(1).map(|m| m.as_str()).unwrap_or("");
                let id = c.get(2).map(|m| m.as_str()).unwrap_or("");
                let form_body = format!("host={host}&id={id}");
                if let Ok(r) = state
                    .http
                    .post("https://videonode.de/api.php")
                    .header(header::USER_AGENT, DEFAULT_UA)
                    .header(header::ORIGIN, "https://videonode.de")
                    .header(header::REFERER, target)
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(form_body)
                    .send()
                    .await
                {
                    if let Ok(v) = r.json::<Value>().await {
                        if let Some(embed_url) = v.get("embedUrl").and_then(|u| u.as_str()) {
                            if embed_url.starts_with("http") {
                                return Json(json!({
                                    "type": "fallback",
                                    "url": embed_url,
                                    "source": format!("videonode-{host}")
                                }))
                                .into_response();
                            }
                        }
                    }
                }
            }
        }
    }

    let referer = reqwest::Url::parse(target)
        .ok()
        .map(|u| format!("{}://{}/", u.scheme(), u.host_str().unwrap_or("")))
        .unwrap_or_default();

    let resp = match state
        .http
        .get(target)
        .header(header::USER_AGENT, DEFAULT_UA)
        .header(header::REFERER, referer)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("embed fetch failed: {e}")),
    };

    let html = match resp.text().await {
        Ok(t) => t,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("embed read failed: {e}")),
    };

    // 1. Filedon direct MP4 extraction via Inertia data-page
    if target.to_lowercase().contains("filedon.co") {
        if let Ok(re) = Regex::new(r#"data-page="([^"]+)""#) {
            if let Some(caps) = re.captures(&html) {
                let raw = html_unescape_basic(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
                if let Ok(page) = serde_json::from_str::<Value>(&raw) {
                    if let Some(mp4) = page.pointer("/props/url").and_then(|v| v.as_str()) {
                        if mp4.starts_with("http") {
                            return Json(json!({ "type": "mp4", "url": mp4, "source": "filedon" })).into_response();
                        }
                    }
                }
            }
        }
    }

    // 2. Dean Edwards packed script -> HLS m3u8
    if let Some(decoded) = unpack_dean_edwards(&html) {
        for pat in [
            r#""hls2":"(https?://[^"]+\.m3u8[^"]*)""#,
            r#""hls3":"(https?://[^"]+)""#,
            r#"(https?://[^\s"']+\.m3u8[^\s"']*)"#,
        ] {
            if let Ok(re) = Regex::new(pat) {
                if let Some(m) = re.captures(&decoded).and_then(|c| c.get(1)) {
                    return Json(json!({ "type": "hls", "url": m.as_str(), "source": "packed" })).into_response();
                }
            }
        }
    }

    // 3. Direct m3u8 fallback
    if let Ok(re) = Regex::new(r#"(https?://[^\s"']+\.m3u8[^\s"']*)"#) {
        if let Some(m) = re.captures(&html).and_then(|c| c.get(1)) {
            return Json(json!({ "type": "hls", "url": m.as_str(), "source": "direct" })).into_response();
        }
    }

    Json(json!({ "type": "fallback", "url": target })).into_response()
}

/* ---------------- NOVELRINGAN (INDONESIAN LIGHT NOVEL / WEB NOVEL) ---------------- */
fn b64_decode_utf8(input: &str) -> String {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    String::from_utf8_lossy(&out).trim().to_string()
}

fn novel_abs_url(path: &str) -> String {
    let p = path.trim();
    if p.is_empty() {
        String::new()
    } else if p.starts_with("http://") || p.starts_with("https://") {
        p.to_string()
    } else if p.starts_with('/') {
        format!("{NOVEL_BASE}{p}")
    } else {
        format!("{NOVEL_BASE}/{p}")
    }
}

fn strip_html_tags(input: &str) -> String {
    let script_re = Regex::new(r"(?is)<script[^>]*>.*?</script>").unwrap();
    let style_re = Regex::new(r"(?is)<style[^>]*>.*?</style>").unwrap();
    let tag_re = Regex::new(r"<[^>]+>").unwrap();
    let ws_re = Regex::new(r"\s+").unwrap();
    let c1 = script_re.replace_all(input, "");
    let c2 = style_re.replace_all(&c1, "");
    let plain = tag_re.replace_all(&c2, " ");
    ws_re.replace_all(&html_unescape_basic(&plain), " ").trim().to_string()
}

fn parse_novel_cards(html: &str) -> Vec<Value> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    // Matches <li> blocks across home rank-row, latest-grid, /top-novel/, /genre/, and /?s= search
    let li_re = Regex::new(r"(?is)<li[^>]*>(.*?)</li>").unwrap();
    let slug_re = Regex::new(r#"href="(?:https?://novelringan\.com)?/series/([^"/]+)/?""#).unwrap();
    let cover_re = Regex::new(r#"data-cover="([^"]+)""#).unwrap();
    let title_alt_re = Regex::new(r#"alt="([^"]+)""#).unwrap();
    let title_anchor_re = Regex::new(r#"(?is)<strong[^>]*class="list-title"[^>]*>\s*<a[^>]*>(.*?)</a>"#).unwrap();
    let rank_name_re = Regex::new(r#"(?is)class="rank-name"[^>]*>(.*?)</span>\s*</a>"#).unwrap();
    let kind_re = Regex::new(r#"(?is)class="list-kind"[^>]*>([^<]+)<"#).unwrap();
    let latest_re = Regex::new(r#"(?is)class="list-latest"[^>]*>\s*<a[^>]*>([^<]+)<"#).unwrap();
    let jsonld_re = Regex::new(r#"(?is)"url":"https://novelringan\.com/series/([^"/]+)/?","name":"([^"]+)""#).unwrap();
    let mut jsonld_titles: HashMap<String, String> = HashMap::new();
    for c in jsonld_re.captures_iter(html) {
        jsonld_titles.insert(c[1].to_string(), html_unescape_basic(&c[2]));
    }

    for li_cap in li_re.captures_iter(html) {
        let block = &li_cap[1];
        let Some(sc) = slug_re.captures(block) else { continue; };
        let slug = sc[1].to_string();
        if slug.is_empty() || seen.contains(&slug) { continue; }
        let img = cover_re
            .captures(block)
            .map(|c| novel_abs_url(&c[1]))
            .unwrap_or_default();
        let title = title_anchor_re
            .captures(block)
            .map(|c| strip_html_tags(&c[1]))
            .filter(|s| !s.is_empty())
            .or_else(|| jsonld_titles.get(&slug).cloned())
            .or_else(|| {
                title_alt_re
                    .captures(block)
                    .map(|c| html_unescape_basic(c[1].trim()))
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                rank_name_re
                    .captures(block)
                    .map(|c| {
                        let s = strip_html_tags(&c[1]);
                        let s = s.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch.is_whitespace());
                        Regex::new(r"(?i)\s+(?:Ch\.|Chapter)\s*\d+.*$").unwrap().replace(s, "").trim().to_string()
                    })
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| slug.replace('-', " "));
        let title = Regex::new(r"(?i)\s+(?:Ch\.|Chapter)\s*\d+.*$").unwrap().replace(&title, "").trim().to_string();
        let status = kind_re
            .captures(block)
            .map(|c| html_unescape_basic(c[1].trim()))
            .unwrap_or_default();
        let latest = latest_re
            .captures(block)
            .map(|c| html_unescape_basic(c[1].trim()))
            .unwrap_or_default();
        seen.insert(slug.clone());
        items.push(json!({
            "slug": slug,
            "title": title,
            "img": img,
            "status": status,
            "latest": latest,
        }));
    }
    items
}

async fn api_novel_list(State(state): State<Arc<AppState>>, Query(q): Query<PageQuery>) -> Response {
    let page = q.page.unwrap_or(1).max(1);
    let url = if let Some(g) = q.genre.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty() && *s != "all") {
        if page > 1 {
            format!("{NOVEL_BASE}/genre/{}/page/{page}/", pct_encode(g))
        } else {
            format!("{NOVEL_BASE}/genre/{}/", pct_encode(g))
        }
    } else {
        match q.sort.as_deref().unwrap_or("latest") {
            "top-harian" => format!("{NOVEL_BASE}/top-novel/?period=harian"),
            "top-mingguan" => format!("{NOVEL_BASE}/top-novel/?period=mingguan"),
            "top-semua" => format!("{NOVEL_BASE}/top-novel/"),
            _ => {
                if page > 1 {
                    format!("{NOVEL_BASE}/page/{page}/")
                } else {
                    format!("{NOVEL_BASE}/")
                }
            }
        }
    };
    let referer = format!("{NOVEL_BASE}/");
    match fetch_html_cached(&state, &url, &referer, LIST_TTL).await {
        Ok((html, hit)) => {
            let items = parse_novel_cards(&html);
            let has_next = html.contains(&format!("/page/{}/", page + 1));
            ok_cached_json(json!({ "data": items, "page": page, "hasNext": has_next }), hit, 180)
        }
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_novel_search(State(state): State<Arc<AppState>>, Query(q): Query<SankaSearchQuery>) -> Response {
    let kw = q.q.trim();
    if kw.is_empty() {
        return ok_cached_json(json!({ "data": [] }), false, 60);
    }
    let url = format!("{NOVEL_BASE}/?s={}", pct_encode(kw));
    let referer = format!("{NOVEL_BASE}/");
    match fetch_html_cached(&state, &url, &referer, LIST_TTL).await {
        Ok((html, hit)) => ok_cached_json(json!({ "data": parse_novel_cards(&html) }), hit, 120),
        Err((s, m)) => json_error(s, m),
    }
}

async fn api_novel_detail(State(state): State<Arc<AppState>>, Path(slug): Path<String>) -> Response {
    let clean = slug.trim().trim_matches('/');
    if clean.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "invalid novel slug");
    }
    let detail_url = format!("{NOVEL_BASE}/series/{}/", pct_encode(clean));
    let ch_url = format!("{NOVEL_BASE}/series/{}/chapters/", pct_encode(clean));
    let referer = format!("{NOVEL_BASE}/");

    let (d_res, c_res) = tokio::join!(
        fetch_html_cached(&state, &detail_url, &referer, DETAIL_TTL),
        fetch_json_cached(&state, &ch_url, false, LIST_TTL),
    );
    let (html, hit) = match d_res {
        Ok(x) => x,
        Err((s, m)) => return json_error(s, m),
    };
    let title = Regex::new(r"(?is)<h1[^>]*>(.*?)</h1>").unwrap()
        .captures(&html)
        .map(|c| strip_html_tags(&c[1]))
        .unwrap_or_else(|| clean.replace('-', " "));
    let cover = Regex::new(r#"(?is)class="cover-img"[^>]*data-cover="([^"]+)""#).unwrap()
        .captures(&html)
        .or_else(|| Regex::new(r#"data-cover="([^"]+)""#).unwrap().captures(&html))
        .map(|c| novel_abs_url(&c[1]))
        .unwrap_or_default();
    let status = Regex::new(r#"(?is)class="series-kind"[^>]*>(.*?)</p>"#).unwrap()
        .captures(&html)
        .map(|c| strip_html_tags(&c[1]))
        .unwrap_or_default();
    let rating = Regex::new(r#"(?is)<dt>Skor</dt>\s*<dd>([^<]+)"#).unwrap()
        .captures(&html)
        .map(|c| c[1].trim().to_string())
        .unwrap_or_default();
    let synopsis = Regex::new(r#"(?is)class="synopsis[^"]*"[^>]*>(.*?)</div>"#).unwrap()
        .captures(&html)
        .map(|c| strip_html_tags(&c[1]))
        .unwrap_or_default();
    let mut orig_title = String::new();
    let mut author = String::new();
    let fact_re = Regex::new(r#"(?is)<dt>([^<]+)</dt>\s*<dd>[^<]*<span[^>]*data-t=['"]([^'"]+)['"]"#).unwrap();
    for fc in fact_re.captures_iter(&html) {
        let k = fc[1].trim().to_lowercase();
        let v = b64_decode_utf8(&fc[2]);
        if k.contains("judul asli") { orig_title = v; }
        else if k.contains("penulis") { author = v; }
    }
    let genre_re = Regex::new(r#"href="/genre/([^"/]+)/?"[^>]*>([^<]+)</a>"#).unwrap();
    let mut genres = Vec::new();
    let mut gseen = HashSet::new();
    for gc in genre_re.captures_iter(&html) {
        let name = html_unescape_basic(gc[2].trim());
        if !name.is_empty() && name.to_lowercase() != "genre" && gseen.insert(gc[1].to_string()) {
            genres.push(json!({ "slug": gc[1].to_string(), "name": name }));
        }
    }
    let chapters: Vec<Value> = c_res
        .ok()
        .and_then(|(v, _)| v.get("chapters").and_then(|x| x.as_array()).cloned())
        .map(|arr| {
            arr.into_iter()
                .filter_map(|row| {
                    let cols = row.as_array()?;
                    let ch_slug = cols.first()?.as_str()?.trim();
                    let label = cols.get(1).and_then(|x| x.as_str()).unwrap_or(ch_slug);
                    let date = cols.get(2).and_then(|x| x.as_str()).unwrap_or("");
                    Some(json!({ "slug": ch_slug, "title": label, "date": date }))
                })
                .collect()
        })
        .unwrap_or_default();

    ok_cached_json(json!({
        "slug": clean,
        "title": title,
        "orig_title": orig_title,
        "author": author,
        "img": cover,
        "status": status,
        "rating": rating,
        "synopsis": synopsis,
        "genres": genres,
        "chapters": chapters,
        "chapter_count": chapters.len(),
    }), hit, 300)
}

async fn api_novel_read(State(state): State<Arc<AppState>>, Path(chapter_slug): Path<String>) -> Response {
    let clean = chapter_slug.trim().trim_matches('/');
    if clean.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "invalid chapter slug");
    }
    let url = format!("{NOVEL_BASE}/{}/", pct_encode(clean));
    let referer = format!("{NOVEL_BASE}/");
    let (html, hit) = match fetch_html_cached(&state, &url, &referer, DETAIL_TTL).await {
        Ok(x) => x,
        Err((s, m)) => return json_error(s, m),
    };
    let title = Regex::new(r"(?is)<h1[^>]*>(.*?)</h1>").unwrap()
        .captures(&html)
        .map(|c| strip_html_tags(&c[1]))
        .unwrap_or_else(|| clean.replace('-', " "));
    let series_re = Regex::new(r#"(?is)class="reader-series"[^>]*>\s*<a[^>]*href="/series/([^"/]+)/?"[^>]*>(.*?)</a>"#).unwrap();
    let (series_slug, series_title) = series_re
        .captures(&html)
        .map(|c| (c[1].to_string(), strip_html_tags(&c[2])))
        .unwrap_or_default();
    let raw_body = if let Some(start) = html.find(r#"class="reader-body""#) {
        let slice = &html[start..];
        let after_gt = slice.find('>').map(|i| i + 1).unwrap_or(0);
        let body_start = &slice[after_gt..];
        let end = body_start.find("</article>").or_else(|| body_start.find(r#"class="reader-nav""#)).unwrap_or(body_start.len());
        body_start[..end].to_string()
    } else {
        String::new()
    };
    let ad_re = Regex::new(r#"(?is)<div[^>]*class="(?:ad-body|nrln)"[^>]*>.*?</div>"#).unwrap();
    let script_re = Regex::new(r"(?is)<script[^>]*>.*?</script>").unwrap();
    let style_re = Regex::new(r"(?is)<style[^>]*>.*?</style>").unwrap();
    let cleaned_body = style_re.replace_all(&script_re.replace_all(&ad_re.replace_all(&raw_body, ""), ""), "").into_owned();
    let p_re = Regex::new(r"(?is)<p[^>]*>(.*?)</p>").unwrap();
    let mut paragraphs: Vec<String> = p_re
        .captures_iter(&cleaned_body)
        .map(|c| strip_html_tags(&c[1]))
        .filter(|s| !s.is_empty())
        .collect();
    if paragraphs.is_empty() && !cleaned_body.is_empty() {
        let fallback = strip_html_tags(&cleaned_body);
        if !fallback.is_empty() { paragraphs.push(fallback); }
    }
    let prev = Regex::new(r#"rel="prev"[^>]*href="/([^"/]+)/?""#).unwrap()
        .captures(&html)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    let next = Regex::new(r#"rel="next"[^>]*href="/([^"/]+)/?""#).unwrap()
        .captures(&html)
        .map(|c| c[1].to_string())
        .unwrap_or_default();

    ok_cached_json(json!({
        "slug": clean,
        "title": title,
        "series_slug": series_slug,
        "series_title": series_title,
        "paragraphs": paragraphs,
        "prev": prev,
        "next": next,
    }), hit, 600)
}

async fn api_img_proxy(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ImgQuery>,
) -> Response {
    let target = q.url.trim();
    if !(target.starts_with("http://") || target.starts_with("https://")) {
        return json_error(StatusCode::BAD_REQUEST, "invalid image url");
    }

    let mut req = state.http.get(target).header(header::USER_AGENT, DEFAULT_UA);
    if target.contains("shinigami") {
        req = req
            .header(header::ORIGIN, SHINIGAMI_ORIGIN)
            .header(header::REFERER, SHINIGAMI_REFERER);
    } else if target.contains("otakudesu") {
        req = req.header(header::REFERER, "https://otakudesu.show/");
    } else if target.contains("samehadaku") {
        req = req.header(header::REFERER, "https://samehadaku.casa/");
    } else if target.contains("anichin") {
        req = req.header(header::REFERER, "https://anichin.moe/");
    } else if target.contains("assetsy.de") || target.contains("lk21") {
        req = req.header(header::REFERER, format!("{LK21_BASE}/"));
    } else if target.contains("dramaboxdb.com") {
        req = req.header(header::REFERER, "https://www.dramaboxdb.com/");
    } else if target.contains("novelringan.com") {
        req = req.header(header::REFERER, format!("{NOVEL_BASE}/"));
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("image fetch failed: {e}")),
    };

    if !resp.status().is_success() {
        return json_error(
            StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY),
            format!("image upstream HTTP {}", resp.status().as_u16()),
        );
    }

    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_string();

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return json_error(StatusCode::BAD_GATEWAY, format!("image read failed: {e}")),
    };

    let mut out = (StatusCode::OK, bytes).into_response();
    if let Ok(hv) = HeaderValue::from_str(&ct) {
        out.headers_mut().insert(header::CONTENT_TYPE, hv);
    }
    out.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=86400, immutable"),
    );
    out
}

async fn notch_html() -> Html<&'static str> {
    Html(include_str!("../static/notch.html"))
}

async fn cat_pet_js() -> Response {
    let mut r = (StatusCode::OK, include_str!("../static/cat-pet.js")).into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/javascript; charset=utf-8"));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600"));
    r
}

async fn api_desktop_status(State(state): State<Arc<AppState>>) -> Json<Value> {
    let cfg = state.desktop_cfg.read().await.clone();
    Json(json!({
        "is_desktop": state.desktop_tx.is_some(),
        "config": cfg,
    }))
}

async fn api_desktop_config_set(
    State(state): State<Arc<AppState>>,
    Json(cfg): Json<DesktopConfig>,
) -> Json<Value> {
    save_desktop_config_file(&cfg);
    *state.desktop_cfg.write().await = cfg.clone();
    if let Some(ref tx) = state.desktop_tx {
        let _ = tx.send(DesktopEvent::ConfigChanged(cfg.clone()));
    }
    Json(json!({ "ok": true, "config": cfg }))
}

async fn api_desktop_action(
    State(state): State<Arc<AppState>>,
    Json(act): Json<DesktopAction>,
) -> Json<Value> {
    if let Some(ref tx) = state.desktop_tx {
        let _ = tx.send(DesktopEvent::Action(act));
        return Json(json!({ "ok": true }));
    }
    Json(json!({ "ok": false, "reason": "not desktop" }))
}

pub fn build_router() -> Router {
    build_router_with_desktop(None)
}

pub fn build_router_with_desktop(
    desktop_tx: Option<tokio::sync::mpsc::UnboundedSender<DesktopEvent>>,
) -> Router {
    let http = Client::builder()
        .http1_title_case_headers()
        .timeout(Duration::from_secs(15))
        .build()
        .expect("failed to build reqwest client");

    let state = Arc::new(AppState {
        http,
        cache: Arc::new(RwLock::new(HashMap::new())),
        analytics: Arc::new(RwLock::new(load_analytics())),
        desktop_cfg: Arc::new(RwLock::new(load_desktop_config())),
        desktop_tx,
    });

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/", get(index_html))
        .route("/notch", get(notch_html))
        .route("/cat-pet.js", get(cat_pet_js))
        .route("/api/desktop/status", get(api_desktop_status))
        .route("/api/desktop/config", axum::routing::post(api_desktop_config_set))
        .route("/api/desktop/action", axum::routing::post(api_desktop_action))
        .route("/api/track", axum::routing::post(api_track))
        .route("/api/analytics", get(api_analytics))
        .route("/api/sources", get(api_sources))
        .route("/api/anime/otakudesu", get(api_otakudesu))
        .route("/api/anime/otakudesu/ongoing", get(api_otakudesu_ongoing))
        .route("/api/anime/otakudesu/completed", get(api_otakudesu_completed))
        .route("/api/anime/otakudesu/schedule", get(api_otakudesu_schedule))
        .route("/api/anime/otakudesu/detail/{id}", get(api_otakudesu_detail))
        .route("/api/anime/otakudesu/episode/{id}", get(api_otakudesu_episode))
        .route("/api/anime/otakudesu/server/{id}", get(api_otakudesu_server))
        .route("/api/anime/otakudesu/genres", get(api_otakudesu_genres))
        .route("/api/anime/otakudesu/genre/{slug}", get(api_otakudesu_by_genre))
        .route("/api/anime/search", get(api_otakudesu_search))
        .route("/api/anime/samehadaku", get(api_samehadaku))
        .route("/api/anime/samehadaku/completed", get(api_samehadaku_completed))
        .route("/api/anime/samehadaku/movies", get(api_samehadaku_movies))
        .route("/api/anime/samehadaku/search", get(api_samehadaku_search))
        .route("/api/anime/samehadaku/detail/{id}", get(api_samehadaku_detail))
        .route("/api/anime/samehadaku/episode/{id}", get(api_samehadaku_episode))
        .route("/api/anime/samehadaku/server/{id}", get(api_samehadaku_server))
        .route("/api/donghua", get(api_donghua))
        .route("/api/donghua/ongoing", get(api_donghua_ongoing))
        .route("/api/donghua/completed", get(api_donghua_completed))
        .route("/api/donghua/search", get(api_donghua_search))
        .route("/api/donghua/episode/{slug}", get(api_donghua_episode))
        .route("/api/film/lk21", get(api_lk21_list))
        .route("/api/film/lk21/comments", get(api_lk21_comments))
        .route("/api/film/lk21/search", get(api_lk21_search))
        .route("/api/drama/dm", get(api_drama_dm))
        .route("/api/drama/dm/info/{id}", get(api_drama_dm_info))
        .route("/api/drama/dm/hls", get(api_drama_dm_hls))
        .route("/api/novel/list", get(api_novel_list))
        .route("/api/novel/search", get(api_novel_search))
        .route("/api/novel/detail/{slug}", get(api_novel_detail))
        .route("/api/novel/read/{chapter_slug}", get(api_novel_read))
        .route("/api/series/nd", get(api_nd_list))
        .route("/api/series/nd/detail/{slug}", get(api_nd_detail))
        .route("/api/series/nd/episode/{slug}", get(api_nd_episode))
        .route("/api/film/lk21/detail/{slug}", get(api_lk21_detail))
        .route("/api/drama/home", get(api_drama_home))
        .route("/api/drama/search", get(api_drama_search))
        .route("/api/drama/info/{id}", get(api_drama_info))
        .route("/api/drama/stream/{id}/{ep}", get(api_drama_stream))
        .route("/api/manhwa/shinigami", get(api_shinigami_list))
        .route("/api/manhwa/shinigami/hero", get(api_shinigami_hero))
        .route("/api/manhwa/shinigami/{id}", get(api_shinigami_detail))
        .route("/api/manhwa/shinigami/chapter/{chapter_id}", get(api_shinigami_chapter))
        .route("/api/shinigami/comments", get(api_shinigami_comments))
        .route("/api/shinigami/sync/profile", get(api_shinigami_sync_profile))
        .route("/api/shinigami/sync/bookmarks", get(api_shinigami_sync_bookmarks))
        .route("/api/shinigami/sync/history", get(api_shinigami_sync_history))
        .route("/api/video-extract", get(api_video_extract))
        .route("/api/proxy/sanka/{*path}", get(api_sanka_proxy))
        .route("/api/img", get(api_img_proxy))
        .layer(CompressionLayer::new())
        .layer(cors)
        .with_state(state)
}

pub async fn run_server_on(listener: tokio::net::TcpListener) {
    let app = build_router();
    axum::serve(listener, app).await.expect("server error");
}

pub async fn run_server_with_desktop(
    listener: tokio::net::TcpListener,
    desktop_tx: tokio::sync::mpsc::UnboundedSender<DesktopEvent>,
) {
    let app = build_router_with_desktop(Some(desktop_tx));
    axum::serve(listener, app).await.expect("server error");
}

pub async fn run_cli() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    println!("manhwaxanime-hub listening on http://localhost:{port}");

    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind failed");
    run_server_on(listener).await;
}
