//! Everything the request handlers share.

use crate::{
    config::Config,
    db::Db,
    error::Result,
    media::{ffmpeg::Tools, transcode::Transcoder},
    net::HttpPool,
    proxy::{fetch, image::Signer, registry::Registry},
    providers::ProviderCache,
    sniffer::Sniffer,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::Deref,
    sync::{
        Arc, Mutex, PoisonError, RwLock,
        atomic::{AtomicBool, AtomicU16, Ordering},
    },
    time::{Duration, Instant},
};
use url::Url;

pub struct Inner {
    pub cfg: Config,
    pub db: Db,
    pub http: HttpPool,
    pub streams: Registry,
    pub signer: Signer,
    pub transcoder: Transcoder,
    pub sniffer: Sniffer,
    pub providers: ProviderCache,
    pub cache: TtlCache,
    tools: RwLock<Tools>,
    port: AtomicU16,
    remote_access: AtomicBool,
    /// Work already under way, so a page that asks again does not start it twice.
    in_flight: Mutex<HashSet<String>>,
    client_log: Mutex<VecDeque<String>>,
}

#[derive(Clone)]
pub struct App(Arc<Inner>);

impl Deref for App {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

/// How to reach one connection's servers: the part of its blueprint shared by every kind of connection.
#[derive(Debug, Clone, Default)]
pub struct Access {
    pub headers: Vec<(String, String)>,
    pub allow_private: bool,
    base: Option<Url>,
}

impl Access {
    pub fn new(headers: Vec<(String, String)>, allow_private: bool, base: Option<Url>) -> Self {
        Self { headers: fetch::clean_headers(headers), allow_private, base }
    }

    pub fn headers_for<'a>(&'a self, url: &Url) -> Vec<(&'a str, &'a str)> {
        fetch::headers_for(&self.headers, self.base.as_ref().unwrap_or(url), url).collect()
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AccessFields {
    headers: HashMap<String, String>,
    allow_private_network: bool,
}

impl App {
    pub fn new(cfg: Config, db: Db) -> Result<Self> {
        let key = match db.setting::<String>("image_key").and_then(|k| STANDARD.decode(k).ok()?.try_into().ok()) {
            Some(k) => k,
            None => {
                let k: [u8; 32] = rand::random();
                db.set_setting("image_key", &STANDARD.encode(k))?;
                k
            }
        };
        let remote = db.setting("remote_access").unwrap_or(false);
        let port = cfg.port;
        Ok(Self(Arc::new(Inner {
            cfg,
            db,
            http: HttpPool::default(),
            streams: Registry::default(),
            signer: Signer::new(key),
            transcoder: Transcoder::default(),
            sniffer: Sniffer::default(),
            providers: ProviderCache::default(),
            cache: TtlCache::default(),
            tools: RwLock::new(Tools { encoder: "libx264".into(), ..Tools::default() }),
            port: AtomicU16::new(port),
            remote_access: AtomicBool::new(remote),
            in_flight: Mutex::default(),
            client_log: Mutex::default(),
        })))
    }

    pub fn tools(&self) -> Tools {
        self.tools.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Looks for FFmpeg and a browser again, using the paths from Settings.
    pub async fn detect_tools(&self) {
        let ffmpeg: Option<String> = self.db.setting("ffmpeg_path");
        let browser: Option<String> = self.db.setting("browser_path");
        let tools = Tools::detect(ffmpeg.as_deref(), crate::sniffer::find_browser(browser.as_deref())).await;
        *self.tools.write().unwrap_or_else(PoisonError::into_inner) = tools;
    }

    pub fn port(&self) -> u16 {
        self.port.load(Ordering::Relaxed)
    }

    pub fn set_port(&self, port: u16) {
        self.port.store(port, Ordering::Relaxed);
    }

    pub fn remote_access(&self) -> bool {
        self.remote_access.load(Ordering::Relaxed)
    }

    pub fn set_remote_access(&self, on: bool) {
        self.remote_access.store(on, Ordering::Relaxed);
    }

    /// Claims a piece of work; `false` means someone else is doing it. Pair with [`App::end`].
    pub fn begin(&self, key: &str) -> bool {
        self.in_flight.lock().unwrap_or_else(PoisonError::into_inner).insert(key.to_string())
    }

    pub fn end(&self, key: &str) {
        self.in_flight.lock().unwrap_or_else(PoisonError::into_inner).remove(key);
    }

    pub fn add_client_log(&self, line: String) {
        let mut log = self.client_log.lock().unwrap_or_else(PoisonError::into_inner);
        if log.len() >= 50 {
            log.pop_front();
        }
        log.push_back(line);
    }

    pub fn client_log(&self) -> Vec<String> {
        self.client_log.lock().unwrap_or_else(PoisonError::into_inner).iter().rev().cloned().collect()
    }

    /// 720 or 1080. Without a choice in Settings, 1080p only on PCs that encode it with time to spare.
    pub fn transcode_height(&self) -> u32 {
        match self.db.setting::<String>("transcode_quality").as_deref() {
            Some("1080p") => 1080,
            Some("720p") => 720,
            _ if self.tools().speed >= 2.0 => 1080,
            _ => 720,
        }
    }

    /// `source` is `conn-<id>`; anything else gets no headers and no LAN access.
    pub fn access_for(&self, source: &str) -> Access {
        let row = source.strip_prefix("conn-").and_then(|id| id.parse().ok()).and_then(|id| self.db.connection(id).ok());
        let Some(row) = row else { return Access::default() };
        let f: AccessFields = serde_json::from_value(row.blueprint).unwrap_or_default();
        Access::new(f.headers.into_iter().collect(), f.allow_private_network, Url::parse(&row.base_url).ok())
    }
}

/// Small in-memory cache for provider answers, so browsing does not hammer upstream sites.
#[derive(Default)]
pub struct TtlCache {
    map: Mutex<HashMap<String, (Instant, serde_json::Value)>>,
}

const MAX_CACHED: usize = 500;

impl TtlCache {
    pub fn get<T: serde::de::DeserializeOwned>(&self, key: &str, ttl: Duration) -> Option<T> {
        let map = self.map.lock().unwrap_or_else(PoisonError::into_inner);
        let (at, value) = map.get(key)?;
        (at.elapsed() < ttl).then(|| serde_json::from_value(value.clone()).ok()).flatten()
    }

    pub fn put<T: serde::Serialize>(&self, key: String, value: &T) {
        let Ok(json) = serde_json::to_value(value) else { return };
        let mut map = self.map.lock().unwrap_or_else(PoisonError::into_inner);
        if map.len() >= MAX_CACHED
            && let Some(oldest) = map.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
        map.insert(key, (Instant::now(), json));
    }

    /// Forgets everything whose key starts with `prefix`.
    pub fn forget(&self, prefix: &str) {
        self.map.lock().unwrap_or_else(PoisonError::into_inner).retain(|k, _| !k.starts_with(prefix));
    }
}
