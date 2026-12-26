//! Everything the request handlers share.

use crate::{
    config::Config,
    db::Db,
    error::Result,
    learn::Reader,
    media::{
        ffmpeg::{ENCODERS, Tools},
        install::Install,
        transcode::Transcoder,
    },
    nearby::Peers,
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
        Arc, Mutex, MutexGuard, PoisonError, RwLock,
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
    measured: tokio::sync::watch::Sender<bool>,
    install: Mutex<Install>,
    port: AtomicU16,
    remote_access: AtomicBool,
    /// Work already under way, so a page that asks again does not start it twice.
    in_flight: Mutex<HashSet<String>>,
    client_log: Mutex<VecDeque<String>>,
    /// When somebody last asked for a page.
    used: Mutex<Instant>,
    reader: Mutex<Reader>,
    peers: Mutex<Peers>,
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
            tools: RwLock::new(Tools { encoder: ENCODERS[0].into(), ..Tools::default() }),
            measured: tokio::sync::watch::Sender::new(false),
            install: Mutex::default(),
            port: AtomicU16::new(port),
            remote_access: AtomicBool::new(remote),
            in_flight: Mutex::default(),
            client_log: Mutex::default(),
            used: Mutex::new(Instant::now()),
            reader: Mutex::default(),
            peers: Mutex::default(),
        })))
    }

    pub fn tools(&self) -> Tools {
        self.tools.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_tools(&self, tools: Tools) {
        *self.tools.write().unwrap_or_else(PoisonError::into_inner) = tools;
    }

    /// Looks for FFmpeg and a browser, using the paths from Settings. This is quick.
    pub async fn find_tools(&self) {
        let ffmpeg: Option<String> = self.db.setting("ffmpeg_path");
        let browser: Option<String> = self.db.setting("browser_path");
        self.set_tools(Tools::find(ffmpeg.as_deref(), crate::sniffer::find_browser(browser.as_deref())).await);
    }

    /// Finds out what this FFmpeg can do and which encoder is the fastest here. That takes some seconds.
    pub async fn measure_tools(&self) {
        self.set_tools(self.tools().measure().await);
        self.measured.send_replace(true);
    }

    pub async fn detect_tools(&self) {
        self.find_tools().await;
        self.measure_tools().await;
    }

    pub async fn tools_measured(&self) {
        let _ = self.measured.subscribe().wait_for(|done| *done).await;
    }

    /// How far the installation of FFmpeg is.
    pub fn install(&self) -> Install {
        self.install.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_install(&self, state: Install) {
        *self.install.lock().unwrap_or_else(PoisonError::into_inner) = state;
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

    /// Somebody is using Rustflix right now.
    pub fn touch(&self) {
        *self.used.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    /// How long nobody has asked for a page.
    pub fn idle(&self) -> Duration {
        self.used.lock().unwrap_or_else(PoisonError::into_inner).elapsed()
    }

    pub fn reader(&self) -> MutexGuard<'_, Reader> {
        self.reader.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every other Rustflix heard of in this network.
    pub fn peers(&self) -> MutexGuard<'_, Peers> {
        self.peers.lock().unwrap_or_else(PoisonError::into_inner)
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
