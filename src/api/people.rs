//! Profiles, and the connections others show in this network.

use super::manage::require_acceptance;
use crate::{
    error::Result,
    nearby::{self, Shared, Shelf},
    profiles::{Profile, Viewer},
    state::App,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Serialize)]
pub struct People {
    profiles: Vec<Profile>,
    /// The one chosen in this browser.
    current: i64,
}

pub async fn profiles(State(app): State<App>, Viewer(current): Viewer) -> Result<Json<People>> {
    Ok(Json(People { profiles: app.db.profiles()?, current }))
}

#[derive(Deserialize)]
pub struct ProfileBody {
    name: String,
    avatar: String,
}

pub async fn add_profile(State(app): State<App>, Json(p): Json<ProfileBody>) -> Result<Json<Profile>> {
    Ok(Json(app.db.add_profile(&p.name, &p.avatar)?))
}

pub async fn change_profile(State(app): State<App>, Path(id): Path<i64>, Json(p): Json<ProfileBody>) -> Result<Json<Profile>> {
    Ok(Json(app.db.change_profile(id, &p.name, &p.avatar)?))
}

pub async fn delete_profile(State(app): State<App>, Path(id): Path<i64>) -> Result<StatusCode> {
    app.db.delete_profile(id)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- Others' Connections ----------------------------------------------------------------------------------------------

/// What this Rustflix shows to the others. Any device in the network may ask.
pub async fn shared(State(app): State<App>) -> Result<Json<Shelf>> {
    Ok(Json(nearby::own_shelf(&app)?))
}

#[derive(Serialize)]
struct Offer {
    #[serde(flatten)]
    connection: Shared,
    host: String,
    /// Already connected here, under whatever name.
    have: bool,
}

#[derive(Serialize)]
pub struct Shown {
    name: String,
    connections: Vec<Offer>,
}

fn compare(app: &App, shelf: Shelf) -> Result<Shown> {
    let own: HashSet<(String, String)> = app
        .db
        .connections()?
        .into_iter()
        .map(|c| Shared { kind: c.kind, name: c.name, blueprint: c.blueprint })
        .map(|c| (c.kind.clone(), c.host()))
        .collect();
    let offer = |c: Shared| {
        let host = c.host();
        Offer { have: own.contains(&(c.kind.clone(), host.clone())), host, connection: c }
    };
    Ok(Shown { name: shelf.name, connections: shelf.connections.into_iter().map(offer).collect() })
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct NearbyQuery {
    /// A device that did not announce itself.
    address: String,
}

pub async fn nearby(State(app): State<App>, Query(q): Query<NearbyQuery>) -> Result<Json<Value>> {
    let found = if q.address.trim().is_empty() { nearby::others(&app).await } else { vec![nearby::at(&app, &q.address).await?] };
    let shown: Vec<Shown> = found.into_iter().map(|s| compare(&app, s)).collect::<Result<_>>()?;
    let sharing = app.db.connections()?.iter().filter(|c| c.shared).count();
    Ok(Json(json!({ "others": shown, "name": nearby::own_name(&app), "sharing": sharing })))
}

/// The shared connections as a text for a friend.
pub async fn code(State(app): State<App>) -> Result<Json<Value>> {
    let shelf = nearby::own_shelf(&app)?;
    Ok(Json(json!({ "count": shelf.connections.len(), "code": nearby::to_code(&shelf)? })))
}

#[derive(Deserialize)]
pub struct CodeBody {
    code: String,
}

/// Looks into a friend's text. Nothing is connected before the user picks something.
pub async fn read_code(State(app): State<App>, Json(b): Json<CodeBody>) -> Result<Json<Shown>> {
    require_acceptance(&app)?;
    Ok(Json(compare(&app, nearby::from_code(&b.code)?)?))
}
