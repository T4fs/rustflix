//! The compiled ES5 frontend. build.rs gives the program a copy, but the one in the project folder wins, so a change to
//! the interface only needs `node web/build.js` and a reload.

use axum::{
    body::Body,
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use std::path::Path;

/// The copy made by build.rs, used when `web/dist` is missing.
const BUILT_IN: [(&str, &[u8]); 5] = [
    ("index.html", include_bytes!(concat!(env!("OUT_DIR"), "/index.html"))),
    ("app.css", include_bytes!(concat!(env!("OUT_DIR"), "/app.css"))),
    ("app.js", include_bytes!(concat!(env!("OUT_DIR"), "/app.js"))),
    ("icon.png", include_bytes!(concat!(env!("OUT_DIR"), "/icon.png"))),
    ("hls.min.js", include_bytes!(concat!(env!("OUT_DIR"), "/hls.min.js"))),
];

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

/// Only these names are looked up on disk, so a request cannot reach any other file.
async fn find(path: &str) -> Option<Vec<u8>> {
    let (_, built_in) = BUILT_IN.iter().find(|(name, _)| *name == path)?;
    let on_disk = tokio::fs::read(Path::new("web/dist").join(path)).await;
    Some(on_disk.unwrap_or_else(|_| built_in.to_vec()))
}

fn serve(path: &str, file: Vec<u8>, headers: &HeaderMap) -> Response {
    let etag = format!("\"{}\"", Sha256::digest(&file).iter().take(12).map(|b| format!("{b:02x}")).collect::<String>());
    // `no-cache` still allows a quick 304, and an update of Rustflix shows up at the next visit.
    let common = [(header::CACHE_CONTROL, "no-cache".to_string()), (header::ETAG, etag.clone())];
    if headers.get(header::IF_NONE_MATCH).is_some_and(|v| v.as_bytes() == etag.as_bytes()) {
        return (StatusCode::NOT_MODIFIED, common).into_response();
    }
    let security = [
        // Everything the page needs comes from this server. hls.js starts its worker from a blob.
        (header::CONTENT_SECURITY_POLICY, "default-src 'self'; script-src 'self' 'unsafe-inline'; worker-src 'self' blob:; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self' blob:; object-src 'none'; frame-ancestors 'self'"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
    ];
    (common, security, [(header::CONTENT_TYPE, mime(path))], Body::from(file)).into_response()
}

/// Files by name; every other path is a page of the app.
pub async fn handler(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return crate::error::AppError::NotFound("Unknown API address".into()).into_response();
    }
    if let Some(file) = find(path).await {
        return serve(path, file, &headers);
    }
    match find("index.html").await {
        Some(file) => serve("index.html", file, &headers),
        None => (StatusCode::NOT_FOUND, "The web interface is missing from this build").into_response(),
    }
}
