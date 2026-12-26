//! Settings, connections, local folders and diagnostics.

use super::play::attachment;
use crate::{
    db::{ConnectionRow, Library, now},
    error::{AppError, Result},
    media::install::{self, Install},
    net::FromThisPc,
    providers::{self, Fetcher, MediaProvider, MediaType, blueprint::Resolver, inspect::Report, local},
    state::{Access, App},
};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path as FsPath, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use url::Url;

// ---- settings -----------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Settings {
    risk_accepted: Option<i64>,
    /// The key itself is never sent back.
    tmdb_key_set: bool,
    ffmpeg_path: String,
    browser_path: String,
    transcode_quality: String,
    playback_mode: String,
    debug_overlay: bool,
    remote_access: bool,
    /// Whether this browser runs on the PC itself and may change paths and remote access.
    on_this_pc: bool,
    /// What Rustflix runs on: `PC` or `phone`.
    machine: &'static str,
    /// Where other devices open Rustflix; missing without a network.
    lan_url: Option<String>,
    /// `ready`, `missing`, `installing` or `failed`.
    ffmpeg: &'static str,
    ffmpeg_problem: Option<String>,
    can_install_ffmpeg: bool,
    /// How the other Rustflixes in this network see this one.
    device_name: String,
}

fn lan_url(app: &App) -> Option<String> {
    crate::discovery::lan_ip().map(|ip| format!("http://{ip}:{}", app.port()))
}

pub async fn settings(State(app): State<App>, Extension(local): Extension<FromThisPc>) -> Json<Settings> {
    let text = |k: &str, default: &str| app.db.setting::<String>(k).unwrap_or_else(|| default.to_string());
    Json(Settings {
        risk_accepted: app.db.setting("risk_accepted"),
        tmdb_key_set: !text("tmdb_api_key", "").is_empty(),
        ffmpeg_path: text("ffmpeg_path", ""),
        browser_path: text("browser_path", ""),
        transcode_quality: text("transcode_quality", "auto"),
        playback_mode: text("playback_mode", "auto"),
        debug_overlay: app.db.setting("debug_overlay").unwrap_or(false),
        remote_access: app.remote_access(),
        on_this_pc: local.0,
        machine: crate::MACHINE,
        lan_url: lan_url(&app),
        ffmpeg: match (app.install(), app.tools().ffmpeg.is_some()) {
            (Install::Running, _) => "installing",
            (_, true) => "ready",
            (Install::Failed(_), _) => "failed",
            _ => "missing",
        },
        ffmpeg_problem: match app.install() {
            Install::Failed(why) => Some(why),
            _ => None,
        },
        can_install_ffmpeg: install::winget().is_some(),
        device_name: crate::nearby::own_name(&app),
    })
}

/// Gets FFmpeg after a click in Settings. Only the person at the PC may install a program there.
pub async fn install_ffmpeg(State(app): State<App>, Extension(local): Extension<FromThisPc>) -> Result<StatusCode> {
    if !local.0 {
        return Err(AppError::Forbidden(format!("FFmpeg can only be installed on the {} itself", crate::MACHINE)));
    }
    install::start(&app);
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SettingsPatch {
    tmdb_api_key: Option<String>,
    ffmpeg_path: Option<String>,
    browser_path: Option<String>,
    transcode_quality: Option<String>,
    playback_mode: Option<String>,
    debug_overlay: Option<bool>,
    remote_access: Option<bool>,
    device_name: Option<String>,
}

/// These settings decide which program the server runs, so only a plain local path to the expected program counts.
fn check_program(path: &str, names: &[&str]) -> Result<()> {
    if path.is_empty() {
        return Ok(());
    }
    let p = FsPath::new(path);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_lowercase();
    let on_network = path.starts_with(r"\\") || path.starts_with("//");
    if on_network || !p.is_absolute() || !p.is_file() || !names.contains(&stem.as_str()) {
        return Err(AppError::BadRequest(format!("{path} is not a usable {} program", names[0])));
    }
    Ok(())
}

const BROWSERS: &[&str] = &["chrome", "msedge", "brave", "chromium", "google-chrome", "google-chrome-stable", "chromium-browser", "microsoft-edge", "brave-browser"];

pub async fn save_settings(
    State(app): State<App>,
    Extension(local): Extension<FromThisPc>,
    Json(p): Json<SettingsPatch>,
) -> Result<StatusCode> {
    if !local.0 && (p.ffmpeg_path.is_some() || p.browser_path.is_some() || p.remote_access.is_some()) {
        return Err(AppError::Forbidden(format!("Program paths and remote access can only be changed on the {} itself", crate::MACHINE)));
    }
    let one_of = |v: &Option<String>, allowed: &[&str]| match v {
        Some(v) if !allowed.contains(&v.as_str()) => Err(AppError::BadRequest(format!("Unknown choice: {v}"))),
        _ => Ok(()),
    };
    one_of(&p.transcode_quality, &["auto", "720p", "1080p"])?;
    one_of(&p.playback_mode, &["auto", "direct", "safe"])?;
    check_program(p.ffmpeg_path.as_deref().unwrap_or_default(), &["ffmpeg"])?;
    check_program(p.browser_path.as_deref().unwrap_or_default(), BROWSERS)?;

    let texts = [
        ("tmdb_api_key", &p.tmdb_api_key),
        ("ffmpeg_path", &p.ffmpeg_path),
        ("browser_path", &p.browser_path),
        ("transcode_quality", &p.transcode_quality),
        ("playback_mode", &p.playback_mode),
        ("device_name", &p.device_name),
    ];
    for (key, value) in texts {
        if let Some(v) = value {
            app.db.set_setting(key, &v.trim())?;
        }
    }
    if let Some(on) = p.debug_overlay {
        app.db.set_setting("debug_overlay", &on)?;
    }
    if let Some(on) = p.remote_access {
        app.db.set_setting("remote_access", &on)?;
        app.set_remote_access(on);
    }
    if p.ffmpeg_path.is_some() || p.browser_path.is_some() {
        app.detect_tools().await;
    }
    if p.tmdb_api_key.is_some_and(|k| !k.trim().is_empty()) {
        for l in app.db.libraries()? {
            let app = app.clone();
            tokio::spawn(async move {
                if let Err(e) = providers::tmdb::enrich(&app, l.id).await {
                    tracing::warn!("TMDB: {e}");
                }
                app.cache.forget(&format!("local-{}", l.id));
            });
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

// ---- connections --------------------------------------------------------------------------------

pub async fn accept_risk(State(app): State<App>) -> Result<Json<Value>> {
    let at = app.db.setting::<i64>("risk_accepted").unwrap_or_else(now);
    app.db.set_setting("risk_accepted", &at)?;
    Ok(Json(json!({ "risk_accepted": at })))
}

pub fn require_acceptance(app: &App) -> Result<()> {
    if app.db.setting::<i64>("risk_accepted").is_some() { Ok(()) } else { Err(AppError::RiskNotAccepted) }
}

pub async fn connections(State(app): State<App>) -> Result<Json<Vec<ConnectionRow>>> {
    Ok(Json(app.db.connections()?))
}

/// Everything that depends on a connection's old definition.
fn forget(app: &App, source: &str) {
    app.providers.forget(source);
    app.cache.forget(&format!("{source}:"));
    app.http.forget(source);
}

#[derive(Deserialize)]
pub struct NewConnection {
    kind: String,
    #[serde(default)]
    name: String,
    blueprint: Value,
}

fn base_url(blueprint: &Value) -> Result<String> {
    let url = blueprint["base_url"].as_str().map(str::trim).filter(|u| !u.is_empty());
    url.map(str::to_string).ok_or_else(|| AppError::BadRequest("The blueprint has no base_url".into()))
}

/// Builds a provider from an unsaved definition, which also validates it.
fn draft(app: &App, kind: &str, blueprint: &Value) -> Result<Arc<dyn MediaProvider>> {
    let base = base_url(blueprint)?;
    providers::build_with(draft_fetcher(app, blueprint, &base), kind, &base, blueprint)
}

fn draft_fetcher(app: &App, blueprint: &Value, base: &str) -> Fetcher {
    let pairs = blueprint["headers"].as_object().into_iter().flatten();
    let headers = pairs.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
    let allow = blueprint["allow_private_network"] == true;
    Fetcher { app: app.clone(), source: "draft".into(), access: Access::new(headers, allow, Url::parse(base).ok()) }
}

pub async fn add_connection(State(app): State<App>, Json(c): Json<NewConnection>) -> Result<Json<ConnectionRow>> {
    require_acceptance(&app)?;
    draft(&app, &c.kind, &c.blueprint)?;
    let base = base_url(&c.blueprint)?;
    let shown = c.blueprint["display_name"].as_str().unwrap_or_default();
    let name = [c.name.trim(), shown.trim(), base.as_str()].into_iter().find(|n| !n.is_empty()).unwrap_or("Connection");
    let id = app.db.insert_connection(&name.chars().take(60).collect::<String>(), &c.kind, &base, &c.blueprint)?;
    // The first check fills in the health pill without delaying the answer.
    let task = app.clone();
    tokio::spawn(async move {
        let _ = run_check(&task, id).await;
    });
    Ok(Json(app.db.connection(id)?))
}

#[derive(Deserialize)]
pub struct ConnectionPatch {
    name: Option<String>,
    enabled: Option<bool>,
    shared: Option<bool>,
    priority: Option<i64>,
    blueprint: Option<Value>,
}

pub async fn update_connection(
    State(app): State<App>,
    Path(id): Path<i64>,
    Json(p): Json<ConnectionPatch>,
) -> Result<Json<ConnectionRow>> {
    let mut row = app.db.connection(id)?;
    let changed = p.blueprint.as_ref().is_some_and(|b| *b != row.blueprint);
    if let Some(b) = p.blueprint {
        draft(&app, &row.kind, &b)?;
        row.base_url = base_url(&b)?;
        row.blueprint = b;
    }
    if let Some(n) = p.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
        row.name = n.chars().take(60).collect();
    }
    row.enabled = p.enabled.unwrap_or(row.enabled);
    if p.shared == Some(true) && crate::nearby::personal(&row.blueprint) {
        return Err(AppError::BadRequest(format!("The address of {} contains your personal access, so it stays on this device", row.name)));
    }
    row.shared = p.shared.unwrap_or(row.shared);
    row.priority = p.priority.unwrap_or(row.priority);
    app.db.update_connection(&row)?;
    forget(&app, &row.source_id());
    if changed {
        // Read with other rules, so it may have been wrong.
        app.db.forget_titles(&row.source_id())?;
    }
    Ok(Json(app.db.connection(id)?))
}

pub async fn delete_connection(State(app): State<App>, Path(id): Path<i64>) -> Result<StatusCode> {
    app.db.delete_connection(id)?;
    forget(&app, &format!("conn-{id}"));
    Ok(StatusCode::NO_CONTENT)
}

async fn run_check(app: &App, id: i64) -> Result<String> {
    let row = app.db.connection(id)?;
    let start = Instant::now();
    let home = async { providers::build(app, &row)?.home().await };
    let result = tokio::time::timeout(Duration::from_secs(30), home)
        .await
        .unwrap_or_else(|_| Err(AppError::Upstream("The site took too long to answer".into())));
    let sniff = row.blueprint["stream_resolver"] == json!(Resolver::HeadlessSniff);
    let status = match result {
        Err(e) => format!("Error: {e}"),
        Ok(_) if sniff && app.tools().browser.is_none() => "Needs Sniffer".into(),
        // A stream-only Stremio add-on has no lists, and that is fine.
        Ok(f) if f.shelves.is_empty() && row.kind != "stremio" => "Error: no titles found, check the cards rule".into(),
        Ok(_) => format!("Online • {}ms", start.elapsed().as_millis()),
    };
    app.db.set_connection_status(id, &status)?;
    Ok(status)
}

pub async fn check_connection(State(app): State<App>, Path(id): Path<i64>) -> Result<Json<Value>> {
    let status = run_check(&app, id).await?;
    Ok(Json(json!({ "status": status })))
}

/// Cookies and tokens are secrets, so a shared blueprint leaves them out unless asked.
pub fn without_secrets(mut blueprint: Value) -> Value {
    if let Some(h) = blueprint.get_mut("headers").and_then(Value::as_object_mut) {
        h.retain(|k, _| !matches!(k.to_lowercase().as_str(), "cookie" | "authorization" | "x-api-key"));
    }
    blueprint
}

#[derive(Deserialize)]
pub struct ExportQuery {
    #[serde(default)]
    secrets: u8,
}

pub async fn export_connection(State(app): State<App>, Path(id): Path<i64>, Query(q): Query<ExportQuery>) -> Result<Response> {
    let row = app.db.connection(id)?;
    let blueprint = if q.secrets == 1 { row.blueprint } else { without_secrets(row.blueprint) };
    let file = json!({ "rustflix_connection": 1, "kind": row.kind, "name": row.name, "blueprint": blueprint });
    let text = serde_json::to_string_pretty(&file)?;
    Ok(([(header::CONTENT_TYPE, "application/json".to_string()), attachment(&row.name)], text).into_response())
}

#[derive(Deserialize)]
pub struct InspectBody {
    url: String,
    #[serde(default)]
    allow_private_network: bool,
    #[serde(default)]
    headers: serde_json::Map<String, Value>,
}

pub async fn inspect(State(app): State<App>, Json(b): Json<InspectBody>) -> Result<Json<Report>> {
    require_acceptance(&app)?;
    let fields = json!({ "headers": b.headers, "allow_private_network": b.allow_private_network });
    let fetcher = draft_fetcher(&app, &fields, &b.url);
    let mut report = tokio::time::timeout(Duration::from_secs(75), providers::inspect::inspect(&fetcher, &b.url))
        .await
        .map_err(|_| AppError::Upstream("The site took too long to inspect".into()))??;
    for c in &mut report.preview {
        providers::present(&app, "", &report.name, c);
    }
    Ok(Json(report))
}

#[derive(Deserialize)]
pub struct TestBody {
    kind: String,
    blueprint: Value,
    /// `home`, `search`, `details` or `stream`.
    action: String,
    #[serde(default)]
    query: String,
    #[serde(default)]
    item: String,
    #[serde(default)]
    episode: String,
}

/// The Live Test Console: runs an unsaved blueprint and returns exactly what it extracted.
pub async fn test_console(State(app): State<App>, Json(t): Json<TestBody>) -> Result<Json<Value>> {
    require_acceptance(&app)?;
    let start = Instant::now();
    let work = async {
        let p = draft(&app, &t.kind, &t.blueprint)?;
        Ok::<Value, AppError>(match t.action.as_str() {
            "home" => serde_json::to_value(p.home().await?)?,
            "search" => serde_json::to_value(p.search(&t.query, 1).await?)?,
            "details" => serde_json::to_value(p.details(&t.item).await?)?,
            "stream" => {
                let episode = Some(t.episode.as_str()).filter(|e| !e.is_empty());
                serde_json::to_value(p.resolve_streams(&t.item, episode).await?)?
            }
            other => return Err(AppError::BadRequest(format!("Unknown test: {other}"))),
        })
    };
    let result = tokio::time::timeout(Duration::from_secs(55), work)
        .await
        .unwrap_or_else(|_| Err(AppError::Upstream("The test took too long".into())));
    let ms = start.elapsed().as_millis() as u64;
    // A failed rule is a result here, not a failed request.
    Ok(Json(match result {
        Ok(data) => json!({ "ok": true, "ms": ms, "data": data }),
        Err(e) => json!({ "ok": false, "ms": ms, "message": e.to_string() }),
    }))
}

// ---- local folders ------------------------------------------------------------------------------

pub async fn libraries(State(app): State<App>) -> Result<Json<Vec<Library>>> {
    Ok(Json(app.db.libraries()?))
}

#[derive(Deserialize)]
pub struct NewLibrary {
    folder_path: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    media_type: MediaType,
}

pub async fn add_library(State(app): State<App>, Json(l): Json<NewLibrary>) -> Result<Json<Library>> {
    let typed = l.folder_path.trim().trim_matches('"');
    let path = PathBuf::from(typed);
    // Opening \\server\share would send this account's Windows credentials to that server.
    if typed.starts_with(r"\\") || typed.starts_with("//") {
        return Err(AppError::BadRequest("Network paths are not supported. Map the share to a drive letter first.".into()));
    }
    if !path.is_absolute() || !path.is_dir() {
        let example = if cfg!(windows) { r"D:\Videos\Movies" } else { "/home/me/Videos" };
        return Err(AppError::BadRequest(format!("There is no folder {typed} on this {}. Enter the full path, for example {example}", crate::MACHINE)));
    }
    if path.parent().is_none() {
        return Err(AppError::BadRequest("Choose a folder, not a whole drive".into()));
    }
    let folder = path.to_string_lossy().trim_end_matches(['/', '\\']).to_string();
    let last = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = if l.name.trim().is_empty() { last } else { l.name.trim().chars().take(60).collect() };
    let id = app.db.insert_library(&name, &folder, l.media_type.as_str())?;
    local::scan_library(&app, id).await?;
    Ok(Json(app.db.library(id)?))
}

pub async fn scan_library(State(app): State<App>, Path(id): Path<i64>) -> Result<Json<Library>> {
    local::scan_library(&app, id).await?;
    Ok(Json(app.db.library(id)?))
}

/// Removes the folder from Rustflix; the files themselves are never touched.
pub async fn delete_library(State(app): State<App>, Path(id): Path<i64>) -> Result<StatusCode> {
    app.db.delete_library(id)?;
    let source = format!("local-{id}");
    app.providers.forget(&source);
    app.cache.forget(&source);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct FolderQuery {
    #[serde(default)]
    path: String,
}

#[derive(Serialize)]
struct Folder {
    name: String,
    path: String,
}

/// Where the picker starts: the folders most people keep videos in, then the storage as a whole.
fn starting_points(storage: &[PathBuf]) -> Vec<Folder> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let mut usual: Vec<(String, PathBuf)> = Vec::new();
    if let Some(home) = storage.first().or(home.as_ref()) {
        usual.extend(["Movies", "Videos", "Download", "Downloads", "DCIM"].map(|n| (n.to_string(), home.join(n))));
    }
    for (i, path) in storage.iter().enumerate() {
        usual.push((if i == 0 { "All folders" } else { "Memory card" }.to_string(), path.clone()));
    }
    if cfg!(windows) {
        usual.extend(('A'..='Z').map(|d| (format!("Drive {d}:"), PathBuf::from(format!("{d}:\\")))));
    } else if storage.is_empty() {
        usual.push(("All folders".into(), "/".into()));
    }
    let found = usual.into_iter().filter(|(_, p)| p.is_dir());
    found.map(|(name, p)| Folder { name, path: p.to_string_lossy().into_owned() }).collect()
}

/// Folder picker for the browser on the PC. Other devices may not look around in the file system.
pub async fn folders(State(app): State<App>, Extension(local): Extension<FromThisPc>, Query(q): Query<FolderQuery>) -> Result<Json<Value>> {
    if !local.0 {
        return Err(AppError::Forbidden(format!("Folders can only be browsed on the {} itself. You can still type a path.", crate::MACHINE)));
    }
    if q.path.is_empty() {
        return Ok(Json(json!({ "path": "", "parent": null, "folders": starting_points(&app.cfg.folders) })));
    }
    let path = PathBuf::from(&q.path);
    if q.path.starts_with(r"\\") || !path.is_absolute() {
        return Err(AppError::BadRequest("Enter a full local path".into()));
    }
    let mut list: Vec<String> = std::fs::read_dir(&path)?
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with(['.', '$']))
        .collect();
    list.sort_by_key(|n| n.to_lowercase());
    let full: Vec<Folder> = list.into_iter().map(|name| Folder { path: path.join(&name).to_string_lossy().into_owned(), name }).collect();
    // From the top of the storage, Back leads to the starting points.
    let top = app.cfg.folders.contains(&path);
    let parent = path.parent().filter(|_| !top).map_or(String::new(), |p| p.to_string_lossy().into_owned());
    Ok(Json(json!({ "path": q.path, "parent": parent, "folders": full })))
}

// ---- diagnostics --------------------------------------------------------------------------------

fn folder_size(dir: &FsPath) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => folder_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

pub async fn diagnostics(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let tools = app.tools();
    let shown = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string());
    let dir = app.cfg.cache_dir.clone();
    let cache = tokio::task::spawn_blocking(move || folder_size(&dir)).await.unwrap_or(0);
    Ok(Json(json!({
        "version": env!("RUSTFLIX_VERSION"),
        "lan_url": lan_url(&app),
        "ffmpeg": shown(&tools.ffmpeg),
        "ffmpeg_version": tools.ffmpeg_version,
        "encoder": tools.encoder,
        "encoder_speed": (tools.speed * 10.0).round() / 10.0,
        "transcode_height": app.transcode_height(),
        "browser": shown(&tools.browser),
        "sniffer_built_in": cfg!(feature = "sniffer"),
        "running_transcodes": app.transcoder.running().await,
        "cache_mb": cache / (1024 * 1024),
        "your_browser": headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()),
        "client_log": app.client_log(),
    })))
}

#[derive(Deserialize)]
pub struct LogBody {
    message: String,
}

/// JavaScript errors reported by the iPad, which has no console of its own.
pub async fn client_log(State(app): State<App>, Json(b): Json<LogBody>) -> StatusCode {
    let line: String = b.message.chars().filter(|c| !c.is_control()).take(400).collect();
    tracing::warn!("Browser error: {line}");
    app.add_client_log(line);
    StatusCode::NO_CONTENT
}

pub async fn clear_cache(State(app): State<App>) -> Result<StatusCode> {
    app.cache.forget("");
    for dir in [app.cfg.images_dir(), app.cfg.cache_dir.join("subtitles")] {
        match tokio::fs::remove_dir_all(dir).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_leave_out_secrets() {
        let b = without_secrets(json!({"headers": {"Cookie": "s=1", "Referer": "https://a.test", "authorization": "x"}}));
        assert_eq!(b["headers"], json!({"Referer": "https://a.test"}));
    }

    #[test]
    fn program_paths_are_checked() {
        assert!(check_program("", &["ffmpeg"]).is_ok());
        assert!(check_program(r"\\evil\share\ffmpeg.exe", &["ffmpeg"]).is_err());
        assert!(check_program("ffmpeg", &["ffmpeg"]).is_err());
        let me = std::env::current_exe().unwrap();
        assert!(check_program(me.to_str().unwrap(), &["ffmpeg"]).is_err());
    }
}
