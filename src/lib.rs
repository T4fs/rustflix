//! Rustflix: a small home streaming server whose web interface runs on old and new devices, down to an iPad 4 (iOS 10.3.3).

pub mod api;
pub mod config;
pub mod db;
pub mod discovery;
pub mod error;
pub mod learn;
pub mod media;
pub mod nearby;
pub mod net;
pub mod profiles;
pub mod providers;
pub mod proxy;
pub mod server;
pub mod sniffer;
pub mod state;
pub mod suggest;
pub mod titles;
pub mod web;

/// What Rustflix runs on, for messages.
pub const MACHINE: &str = if cfg!(target_os = "android") { "phone" } else { "PC" };

use axum::{Router, middleware};
use state::App;
use std::time::Duration;
use tower_http::compression::CompressionLayer;

/// The complete application. Only JSON and the web files are compressed; media must keep exact byte ranges.
pub fn router(app: &App) -> Router {
    Router::new()
        .merge(api::routes().layer(CompressionLayer::new()))
        .merge(api::media_routes())
        .merge(proxy::routes())
        .fallback(web::handler)
        .layer(middleware::from_fn_with_state(app.clone(), net::lan_guard))
        .with_state(app.clone())
}

/// Background work: stopping idle transcodes.
pub fn spawn_reaper(app: &App) {
    let app = app.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        loop {
            tick.tick().await;
            app.transcoder.reap(media::transcode::IDLE_LIMIT).await;
        }
    });
}
