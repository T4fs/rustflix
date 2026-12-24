//! The proxy between the iPad and upstream servers.

pub mod dash;
pub mod fetch;
pub mod hls;
pub mod image;
pub mod registry;
pub mod subtitle;

use crate::{
    error::{AppError, Result},
    media::range,
    net::read_limited,
    state::App,
};
use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, header},
    response::Response,
    routing::get,
};
use hls::{Audience, Role};
use registry::{Kind, Stream, Target};
use serde::Deserialize;
use tower_http::cors::{Any, CorsLayer};
use url::Url;

const MAX_PLAYLIST: usize = 16 * 1024 * 1024;
pub const HLS_MIME: &str = "application/vnd.apple.mpegurl";

pub fn routes() -> Router<App> {
    // Tokens and signatures are the access control here, so any origin may read the bytes.
    let cors = CorsLayer::new().allow_origin(Any).allow_headers(Any).expose_headers(Any);
    Router::new()
        .route("/api/proxy/hls/{token}/{*path}", get(hls_handler))
        .route("/api/proxy/dash/{token}/{*path}", get(dash::handler))
        .route("/api/proxy/media/{token}", get(media_handler))
        .route("/api/proxy/image", get(image::handler))
        .route("/api/proxy/subtitle", get(subtitle::handler))
        .layer(cors)
}

fn mime_for(ext: &str) -> &'static str {
    match ext {
        "m3u8" => HLS_MIME,
        "m4s" | "mp4" | "m4v" => "video/mp4",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ac3" => "audio/ac3",
        "mp3" => "audio/mpeg",
        "vtt" => "text/vtt",
        "key" => "application/octet-stream",
        _ => "video/mp2t",
    }
}

#[derive(Deserialize)]
struct HlsQuery {
    /// Set by the transcoder (see `hls::Audience`).
    raw: Option<u8>,
}

async fn hls_handler(
    State(app): State<App>,
    Path((token, path)): Path<(String, String)>,
    Query(q): Query<HlsQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let stream = app.streams.get(&token)?;
    if stream.kind != Kind::Hls {
        return Err(AppError::BadRequest("This token is not an HLS stream".into()));
    }
    let audience = if q.raw == Some(1) { Audience::Transcoder } else { Audience::Ipad };
    if path == "master.m3u8" {
        let url = stream.remote()?.url.clone();
        return playlist(&app, &stream, &url, audience).await;
    }
    let bad = || AppError::NotFound("Unknown stream part".into());
    let (role, file) = path.split_once('/').ok_or_else(bad)?;
    let (id, ext) = file.split_once('.').ok_or_else(bad)?;
    let url = stream.url(id.parse().map_err(|_| bad())?)?;
    match role {
        "p" => playlist(&app, &stream, &url, audience).await,
        "s" | "k" => {
            let resp = fetch::get(&app, stream.remote()?, &url, &headers).await?;
            fetch::forward(resp, &headers, mime_for(ext))
        }
        _ => Err(bad()),
    }
}

async fn playlist(app: &App, stream: &Stream, url: &Url, audience: Audience) -> Result<Response> {
    let resp = fetch::get(app, stream.remote()?, url, &HeaderMap::new()).await?;
    // Relative addresses are relative to where redirects ended.
    let base = resp.url().clone();
    let body = read_limited(resp, MAX_PLAYLIST).await?;
    let text = String::from_utf8_lossy(&body);
    let token = &stream.token;
    let out = hls::rewrite(&text, &base, audience, |role, url| {
        let suffix = if audience == Audience::Transcoder && role == Role::Playlist { "?raw=1" } else { "" };
        format!("/api/proxy/hls/{token}/{}{suffix}", role.path(stream.intern(url.as_str())))
    })?;
    text_response(out, HLS_MIME)
}

pub fn text_response(text: String, mime: &str) -> Result<Response> {
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, text.len())
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from(text))
        .map_err(|e| AppError::Internal(e.to_string()))
}

async fn media_handler(State(app): State<App>, Path(token): Path<String>, headers: HeaderMap) -> Result<Response> {
    let stream = app.streams.get(&token)?;
    if stream.kind != Kind::Progressive {
        return Err(AppError::BadRequest("This token is not a video file".into()));
    }
    match &stream.target {
        Target::File(path) => range::serve_file(path, &headers).await,
        Target::Embedded { .. } => Err(AppError::BadRequest("This token is not a video file".into())),
        Target::Remote(r) => {
            let resp = fetch::get(&app, r, &r.url, &headers).await?;
            let upstream = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
            // Many hosts label MP4 as a generic download, which iOS will not play.
            let mime = if upstream.starts_with("video/") { upstream.to_string() } else { "video/mp4".to_string() };
            fetch::forward(resp, &headers, &mime)
        }
    }
}
