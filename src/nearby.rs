//! Others' Connections: every Rustflix keeps its connections to itself, and shows those its owner has chosen to the other
//! ones in the same home network. There is no server in between. For friends elsewhere the same connections fit into a text.
//!
//! Cookies and access keys never leave this device, and only what is marked as shared is visible at all.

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
}

impl Shared {
    fn from(row: ConnectionRow) -> Self {
        let mut blueprint = without_secrets(row.blueprint);
        // Whether a source may reach into a home network is for each home to decide.
        if let Some(o) = blueprint.as_object_mut() {
            o.remove("allow_private_network");
        }
        Self { kind: row.kind, name: row.name, blueprint }
    }

    /// The part of the address that tells two sources apart.
    pub fn host(&self) -> String {
        let base = self.blueprint["base_url"].as_str().unwrap_or_default();
        url::Url::parse(base).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_lowercase())).unwrap_or_default()
    }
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
    let shared = app.db.connections()?.into_iter().filter(|c| c.shared && c.enabled).map(Shared::from).collect();
    Ok(Shelf { id: own_id(app), name: own_name(app), connections: shared })
}

/// Other people's text is not trusted: known kinds, short names, a web address, and no secrets or odd headers.
fn accept(shelf: Shelf) -> Shelf {
    let ok = |c: &Shared| matches!(c.kind.as_str(), "site" | "stremio" | "m3u") && !c.host().is_empty() && c.blueprint.to_string().len() < 60_000;
    let clean = |c: Shared| Shared {
        name: c.name.chars().filter(|c| !c.is_control()).take(60).collect(),
        kind: c.kind,
        blueprint: {
            let mut b = without_secrets(c.blueprint);
            if let Some(o) = b.as_object_mut() {
                o.remove("allow_private_network");
            }
            b
        },
    };
    Shelf {
        id: shelf.id.chars().filter(char::is_ascii_alphanumeric).take(32).collect(),
        name: shelf.name.chars().filter(|c| !c.is_control()).take(40).collect(),
        connections: shelf.connections.into_iter().filter(ok).take(MOST).map(clean).collect(),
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
    Ok(accept(shelf))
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
    Ok(accept(serde_json::from_slice(&json).map_err(|_| wrong())?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shelf() -> Shelf {
        let blueprint = json!({"base_url": "https://www.example.com/films", "headers": {"Referer": "https://example.com/"}, "extractors": {"cards": "div.card"}});
        Shelf { id: "abc123".into(), name: "Living room".into(), connections: vec![Shared { kind: "site".into(), name: "Example".into(), blueprint }] }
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
    fn secrets_and_nonsense_from_others_are_dropped() {
        let mut s = shelf();
        s.connections[0].blueprint["headers"]["Cookie"] = json!("session=1");
        s.connections[0].blueprint["allow_private_network"] = json!(true);
        s.connections.push(Shared { kind: "program".into(), name: "x".into(), blueprint: json!({"base_url": "https://a.example"}) });
        s.connections.push(Shared { kind: "site".into(), name: "x".into(), blueprint: json!({"base_url": "file:///etc"}) });
        s.name = format!("A\u{7}{}", "b".repeat(100));
        let got = accept(s);
        assert_eq!(got.connections, shelf().connections);
        assert_eq!(got.name.chars().count(), 40);
        assert_eq!(got.connections[0].host(), "example.com");
    }
}
