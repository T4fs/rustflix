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
    let own = app.db.connections()?.into_iter().map(|c| Shared { kind: c.kind, name: c.name, blueprint: c.blueprint, about: String::new() }.place());
    let own: HashSet<String> = own.collect();
    let offer = |c: Shared| Offer { have: own.contains(&c.place()), host: c.host(), connection: c };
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

/// The list everyone can see, whatever network they are in.
pub async fn public(State(app): State<App>) -> Result<Json<Shown>> {
    Ok(Json(compare(&app, nearby::public(&app).await?)?))
}

#[derive(Deserialize)]
pub struct CodeQuery {
    /// Only this connection.
    id: Option<i64>,
}

/// The shared connections as a text for a friend.
pub async fn code(State(app): State<App>, Query(q): Query<CodeQuery>) -> Result<Json<Value>> {
    let shelf = q.id.map_or_else(|| nearby::own_shelf(&app), |id| nearby::single(&app, id))?;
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
