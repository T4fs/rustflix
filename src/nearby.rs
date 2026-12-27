//! Others' Connections: every Rustflix keeps its connections on its own device and shows them to the other ones in the same
//! home network, except those its owner has hidden. There is no server in between. For friends elsewhere the same
//! connections fit into a text.
//!
//! Cookies and access keys never leave this device. Some playlists and add-ons carry the key in their address; those are
//! never shared.
//!
//! The public list is different: it is read from GitHub, and nothing gets onto it by itself. Someone suggests a connection
//! there, and the maker of Rustflix approves it.

use crate::{
    api::without_secrets,
    db::ConnectionRow,
    error::{AppError, Result},
    net::{is_private_ip, read_limited},
    state::App,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use futures::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{IpAddr, SocketAddr},
    time::Duration,
};

pub const SERVICE: &str = "_rustflix._tcp.local.";
const PATIENCE: Duration = Duration::from_secs(4);
const MOST: usize = 60;
/// The public list, kept on a branch of its own in the repository of Rustflix.
const PUBLIC: &str = "https://raw.githubusercontent.com/T4fs/rustflix/connections/connections.json";
const PUBLIC_MOST: usize = 500;

/// Another Rustflix that has announced itself in this network.
#[derive(Debug, Clone, PartialEq)]
pub struct Peer {
    pub id: String,
    pub address: SocketAddr,
}

pub type Peers = HashMap<String, Peer>;

/// A connection as it is handed to somebody else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shared {
    pub kind: String,
    pub name: String,
    pub blueprint: Value,
    /// What is in it, for the public list.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
}

/// What may travel. Anything can be a key, so only headers that never are one go along.
fn fit_to_share(blueprint: Value) -> Value {
    let mut b = without_secrets(blueprint);
    if let Some(h) = b.get_mut("headers").and_then(Value::as_object_mut) {
        h.retain(|k, _| matches!(k.to_lowercase().as_str(), "referer" | "origin" | "user-agent" | "accept" | "accept-language"));
    }
    // Whether a source may reach into a home network is for each home to decide.
    if let Some(o) = b.as_object_mut() {
        o.remove("allow_private_network");
    }
    b
}

impl Shared {
    fn from(row: ConnectionRow) -> Self {
        Self { kind: row.kind, name: row.name, blueprint: fit_to_share(row.blueprint), about: String::new() }
    }

    fn address(&self) -> Option<url::Url> {
        url::Url::parse(self.blueprint["base_url"].as_str()?).ok()
    }

    pub fn host(&self) -> String {
        self.address().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_lowercase())).unwrap_or_default()
    }

    /// Tells two sources apart. A website is known by its host, but one host may offer many playlists and add-ons.
    pub fn place(&self) -> String {
        let port = self.address().and_then(|u| u.port()).map(|p| format!(":{p}")).unwrap_or_default();
        let path = self.address().filter(|_| self.kind != "site").map(|u| format!("{}?{}", u.path().trim_end_matches('/'), u.query().unwrap_or_default())).unwrap_or_default();
        format!("{} {}{port}{path}", self.kind, self.host())
    }
}

/// Whether an address lets its owner in by itself: `https://name:word@host`, `?token=...`, or a key as part of the path, as
/// configured add-ons have it.
fn opens_doors(address: &str) -> bool {
    const NAMES: [&str; 12] = ["user", "pass", "pwd", "token", "key", "auth", "secret", "sig", "session", "login", "account", "mac"];
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let (host, path) = path.split_once("://").map_or(("", path), |(_, rest)| rest.split_once('/').unwrap_or((rest, "")));
    let named = |pair: &str| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let name = name.to_lowercase();
        // A template such as `?key={query}` holds no key.
        !value.is_empty() && !value.starts_with('{') && NAMES.iter().any(|n| name.contains(n))
    };
    let odd = |part: &str| {
        let plain = part.chars().filter(char::is_ascii_alphanumeric).count();
        part.contains('=') || part.starts_with("eyJ") || (plain >= 20 && part.len() - plain < 3 && part.contains(|c: char| c.is_ascii_digit()) && part.contains(char::is_alphabetic))
    };
    host.contains('@') || query.split('&').any(named) || path.split('/').any(odd)
}

/// The address of this connection, or one of its templates, holds a personal key.
pub fn personal(blueprint: &Value) -> bool {
    fn any(v: &Value) -> bool {
        match v {
            Value::String(s) => opens_doors(s),
            Value::Object(o) => o.values().any(any),
            Value::Array(a) => a.iter().any(any),
            _ => false,
        }
    }
    any(&blueprint["base_url"]) || any(&blueprint["endpoints"])
}

/// What one Rustflix shows to the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub id: String,
    pub name: String,
    pub connections: Vec<Shared>,
}

/// The name of this device, as others see it.
pub fn own_name(app: &App) -> String {
    let set: Option<String> = app.db.setting("device_name");
    let system = || ["RUSTFLIX_NAME", "COMPUTERNAME", "HOSTNAME"].iter().find_map(|k| std::env::var(k).ok());
    set.or_else(system).map(|n| n.trim().chars().take(40).collect::<String>()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Rustflix on a {}", crate::MACHINE))
}

/// Tells this Rustflix from the others; made once by chance.
pub fn own_id(app: &App) -> String {
    app.db.setting("device_id").unwrap_or_else(|| {
        let id = format!("{:016x}", rand::random::<u64>());
        let _ = app.db.set_setting("device_id", &id);
        id
    })
}

pub fn own_shelf(app: &App) -> Result<Shelf> {
    let shared = app.db.connections()?.into_iter().filter(|c| c.shared && c.enabled && !personal(&c.blueprint)).map(Shared::from).collect();
    Ok(Shelf { id: own_id(app), name: own_name(app), connections: shared })
}

/// Other people's text is not trusted: known kinds, short names, a web address, and no secrets or odd headers.
fn accept(shelf: Shelf, most: usize) -> Shelf {
    let ok = |c: &Shared| matches!(c.kind.as_str(), "site" | "stremio" | "m3u") && !c.host().is_empty() && c.blueprint.to_string().len() < 60_000;
    let clean = |c: Shared| Shared {
        name: c.name.chars().filter(|c| !c.is_control()).take(60).collect(),
        kind: c.kind,
        blueprint: fit_to_share(c.blueprint),
        about: c.about.chars().filter(|c| !c.is_control()).take(200).collect(),
    };
    Shelf {
        id: shelf.id.chars().filter(char::is_ascii_alphanumeric).take(32).collect(),
        name: shelf.name.chars().filter(|c| !c.is_control()).take(40).collect(),
        connections: shelf.connections.into_iter().filter(ok).take(most).map(clean).collect(),
    }
}

/// Asks one other Rustflix what it shows.
async fn ask(app: &App, address: SocketAddr) -> Result<Shelf> {
    if !is_private_ip(address.ip()) {
        return Err(AppError::Forbidden("Only devices in this home network can be asked".into()));
    }
    let client = app.http.client("nearby", true)?;
    let resp = client.get(format!("http://{address}/api/shared")).timeout(PATIENCE).send().await?.error_for_status()?;
    let body = read_limited(resp, 2 << 20).await?;
    let shelf: Shelf = serde_json::from_slice(&body).map_err(|_| AppError::Upstream("This is not a Rustflix of version 1.1 or later".into()))?;
    Ok(accept(shelf, MOST))
}

/// The public list. It is asked for only when somebody opens it, and then kept for ten minutes.
pub async fn public(app: &App) -> Result<Shelf> {
    if let Some(s) = app.cache.get("public-list", Duration::from_secs(600)) {
        return Ok(s);
    }
    let address = std::env::var("RUSTFLIX_LIST").unwrap_or_else(|_| PUBLIC.into());
    let resp = app.http.client("public", false)?.get(address).timeout(PATIENCE * 2).send().await?.error_for_status()?;
    let body = read_limited(resp, 8 << 20).await?;
    let shelf = read_public(&body)?;
    app.cache.put("public-list".into(), &shelf);
    Ok(shelf)
}

fn read_public(body: &[u8]) -> Result<Shelf> {
    let shelf = serde_json::from_slice(body).map_err(|_| AppError::Upstream("The public list could not be read".into()))?;
    Ok(accept(shelf, PUBLIC_MOST))
}

/// One connection on its own, to suggest it for the public list.
pub fn single(app: &App, id: i64) -> Result<Shelf> {
    let row = app.db.connection(id)?;
    if personal(&row.blueprint) {
        return Err(AppError::BadRequest(format!("The address of {} contains your personal access, so it stays on this device", row.name)));
    }
    let shelf = accept(Shelf { id: String::new(), name: String::new(), connections: vec![Shared::from(row)] }, 1);
    if shelf.connections.is_empty() { Err(AppError::BadRequest("Only websites, add-ons, playlists and APIs can be shared".into())) } else { Ok(shelf) }
}

/// What all others in this network show, in the order of their names.
pub async fn others(app: &App) -> Vec<Shelf> {
    let me = own_id(app);
    let peers: Vec<Peer> = app.peers().values().filter(|p| p.id != me).cloned().collect();
    let mut shelves: Vec<Shelf> = join_all(peers.iter().map(|p| ask(app, p.address))).await.into_iter().flatten().filter(|s| s.id != me).collect();
    shelves.sort_by_key(|s| s.name.to_lowercase());
    shelves.dedup_by(|a, b| a.id == b.id);
    shelves
}

/// The same for a device whose address was typed in, where the network does not let devices find each other.
pub async fn at(app: &App, typed: &str) -> Result<Shelf> {
    let text = typed.trim().trim_start_matches("http://").trim_end_matches('/');
    let wrong = || AppError::BadRequest("Enter the address the other Rustflix shows, for example 192.168.1.20:8080".into());
    let address: SocketAddr = if text.contains(':') { text.parse().map_err(|_| wrong())? } else { SocketAddr::new(text.parse::<IpAddr>().map_err(|_| wrong())?, 8080) };
    let shelf = ask(app, address).await?;
    if shelf.id == own_id(app) { Err(AppError::BadRequest("That is this Rustflix itself".into())) } else { Ok(shelf) }
}

// ---- for friends elsewhere: the shelf as text -----------------------------------------------------------------------

const MARK: &str = "RUSTFLIX1.";

pub fn to_code(shelf: &Shelf) -> Result<String> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::best());
    gz.write_all(&serde_json::to_vec(shelf)?)?;
    Ok(format!("{MARK}{}", URL_SAFE_NO_PAD.encode(gz.finish()?)))
}

/// Reads such a text, also from the middle of a message and with line breaks in it.
pub fn from_code(text: &str) -> Result<Shelf> {
    let wrong = || AppError::BadRequest("This is not a Rustflix code. It starts with RUSTFLIX1.".into());
    let from = text.find(MARK).ok_or_else(wrong)? + MARK.len();
    // Chat apps break long lines, and the words of a message may follow the code.
    let body: String = text[from..].split("\n\n").next().unwrap_or_default().chars().filter(|c| !c.is_whitespace()).collect();
    let end = body.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))).unwrap_or(body.len());
    let packed = URL_SAFE_NO_PAD.decode(&body[..end]).map_err(|_| AppError::BadRequest("The code is incomplete. Copy all of it.".into()))?;
    let mut json = Vec::new();
    GzDecoder::new(packed.as_slice()).take(4 << 20).read_to_end(&mut json).map_err(|_| AppError::BadRequest("The code is damaged. Copy it again.".into()))?;
    Ok(accept(serde_json::from_slice(&json).map_err(|_| wrong())?, MOST))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shelf() -> Shelf {
        let blueprint = json!({"base_url": "https://www.example.com/films", "headers": {"Referer": "https://example.com/"}, "extractors": {"cards": "div.card"}});
        Shelf { id: "abc123".into(), name: "Living room".into(), connections: vec![Shared { kind: "site".into(), name: "Example".into(), blueprint, about: String::new() }] }
    }

    #[test]
    fn a_code_survives_a_chat() {
        let code = to_code(&shelf()).unwrap();
        assert!(code.starts_with("RUSTFLIX1.") && code.len() < 400, "{}", code.len());
        assert_eq!(from_code(&code).unwrap(), shelf());
        let (a, b) = code.split_at(60);
        assert_eq!(from_code(&format!("hey, take this:\n{a}\n{b}\n\nsee you!")).unwrap(), shelf());
        for bad in ["hello", "RUSTFLIX1.", "RUSTFLIX1.AAAA", &code[..code.len() - 20]] {
            assert!(from_code(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_public_list_is_checked_like_everything_from_others() {
        let entry = |i: usize| json!({"kind": "m3u", "name": format!("List {i}"), "about": "Free films\u{7}", "added": "2026-12-27", "blueprint": {"base_url": format!("https://lists.example/{i}.m3u")}});
        let list = json!({"id": "public", "name": "Rustflix", "connections": (0..600).map(entry).collect::<Vec<_>>()});
        let got = read_public(list.to_string().as_bytes()).unwrap();
        assert_eq!((got.connections.len(), got.connections[0].about.as_str()), (PUBLIC_MOST, "Free films"));
        assert!(read_public(b"404: Not Found").is_err());
    }

    #[test]
    fn addresses_with_a_key_inside_are_recognised() {
        for bad in [
            "https://me:secret@tv.example/list.m3u",
            "http://tv.example/get.php?username=me&password=1234&type=m3u",
            "https://films.example/api?api_key=abc",
            "https://addon.example/premium=ABC123/manifest.json",
            "https://addon.example/eyJrZXkiOiJhYmMifQ/manifest.json",
            "https://addon.example/9f8e7d6c5b4a39281706f5e4d3c2b1a0/manifest.json",
        ] {
            assert!(personal(&json!({"base_url": bad})), "{bad}");
        }
        for fine in ["https://films.example", "https://films.example/tv-shows/the-long-way-home-2019/", "https://films.example/list.m3u?type=hd&page=2", "https://addon.example/manifest.json"] {
            assert!(!personal(&json!({"base_url": fine, "endpoints": {"search_url_template": "/search?keyword={query}&page={page}", "catalog_url_template": {"tv": "/tv?page={page}"}}})), "{fine}");
        }
        assert!(personal(&json!({"base_url": "https://films.example", "endpoints": {"home": "/v3/list?token=abc"}})));
    }

    #[test]
    fn secrets_and_nonsense_from_others_are_dropped() {
        let mut s = shelf();
        s.connections[0].blueprint["headers"]["Cookie"] = json!("session=1");
        s.connections[0].blueprint["headers"]["X-My-Token"] = json!("abc");
        s.connections[0].blueprint["allow_private_network"] = json!(true);
        let odd = |kind: &str, base: &str| Shared { kind: kind.into(), name: "x".into(), blueprint: json!({"base_url": base}), about: String::new() };
        s.connections.push(odd("program", "https://a.example"));
        s.connections.push(odd("site", "file:///etc"));
        s.name = format!("A\u{7}{}", "b".repeat(100));
        let got = accept(s, MOST);
        assert_eq!(got.connections, shelf().connections);
        assert_eq!(got.name.chars().count(), 40);
        assert_eq!(got.connections[0].host(), "example.com");
        let place = |kind: &str, base: &str| odd(kind, base).place();
        assert_eq!(place("site", "https://www.example.com/films"), place("site", "http://example.com"));
        assert_ne!(place("site", "http://example.com:81"), place("site", "http://example.com:82"));
        assert_ne!(place("m3u", "https://lists.example/us.m3u"), place("m3u", "https://lists.example/uk.m3u"));
        assert_ne!(place("m3u", "https://lists.example/us.m3u"), place("site", "https://lists.example/us.m3u"));
    }
}
