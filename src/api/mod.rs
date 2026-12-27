//! The JSON API the web interface talks to. Every source looks the same from here.

mod browse;
mod discover;
mod manage;
mod people;
mod play;

pub use browse::{fetch_catalog, fetch_details, fetch_search};
pub use manage::without_secrets;
pub use play::embedded_subtitle;

use crate::{
    error::{AppError, Result},
    providers::Source,
    state::App,
};
use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post, put},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/sources", get(browse::list_sources))
        .route("/api/home", get(browse::home))
        .route("/api/catalog", get(browse::catalog))
        .route("/api/titles", get(discover::titles))
        .route("/api/titles/choices", get(discover::choices))
        .route("/api/search", get(browse::search))
        .route("/api/details", get(browse::details))
        .route("/api/seasons", get(browse::seasons))
        .route("/api/crossmatch", get(browse::crossmatch))
        .route("/api/streams", get(play::streams))
        .route("/api/streams/server", post(play::choose_server))
        .route("/api/streams/{token}/check", get(play::check))
        .route("/api/progress", get(play::item_progress).post(play::save_progress).delete(play::hide_progress))
        .route("/api/mylist", get(play::my_list).post(play::add_to_list).delete(play::remove_from_list))
        .route("/api/transcode/stop", post(play::stop_transcode))
        .route("/api/profiles", get(people::profiles).post(people::add_profile))
        .route("/api/profiles/{id}", put(people::change_profile).delete(people::delete_profile))
        .route("/api/shared", get(people::shared))
        .route("/api/shared/code", get(people::code).post(people::read_code))
        .route("/api/nearby", get(people::nearby))
        .route("/api/public", get(people::public))
        .route("/api/settings", get(manage::settings).post(manage::save_settings))
        .route("/api/connections", get(manage::connections).post(manage::add_connection))
        .route("/api/connections/accept-risk", post(manage::accept_risk))
        .route("/api/connections/inspect", post(manage::inspect))
        .route("/api/connections/test", post(manage::test_console))
        .route("/api/connections/{id}", put(manage::update_connection).delete(manage::delete_connection))
        .route("/api/connections/{id}/check", post(manage::check_connection))
        .route("/api/connections/{id}/export", get(manage::export_connection))
        .route("/api/libraries", get(manage::libraries).post(manage::add_library))
        .route("/api/libraries/{id}", delete(manage::delete_library))
        .route("/api/libraries/{id}/scan", post(manage::scan_library))
        .route("/api/folders", get(manage::folders))
        .route("/api/ffmpeg/install", post(manage::install_ffmpeg))
        .route("/api/diagnostics", get(manage::diagnostics))
        .route("/api/diagnostics/log", post(manage::client_log))
        .route("/api/cache/clear", post(manage::clear_cache))
        .layer(DefaultBodyLimit::max(1024 * 1024))
}

/// Pictures, playlists and segments: never compressed.
pub fn media_routes() -> Router<App> {
    Router::new()
        .route("/api/local/art/{id}", get(play::art))
        .route("/api/local/still/{id}", get(play::still))
        .route("/api/transcode/{token}/index.m3u8", get(play::transcode_playlist))
        .route("/api/transcode/s/{key}/{file}", get(play::transcode_segment))
}

fn find_source(app: &App, id: &str) -> Result<Source> {
    crate::providers::sources(app)?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| AppError::NotFound("This source is not connected or is turned off".into()))
}
