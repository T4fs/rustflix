//! Opaque stream tokens. The iPad only ever sees `/api/proxy/.../<token>/...`; upstream addresses and
//! headers stay in memory here, so the proxy cannot be used as an open relay.

use crate::{
    error::{AppError, Result},
    media::ffmpeg::Probe,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use url::Url;

const TOKEN_TTL: Duration = Duration::from_secs(12 * 3600);
const MAX_TOKENS: usize = 5000;
/// Addresses remembered per stream. A live playlist keeps producing new ones, so the oldest are dropped.
const MAX_URLS: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Hls,
    Dash,
    /// MP4 and friends, served with HTTP Range.
    Progressive,
    Subtitle,
}

#[derive(Debug, Clone)]
pub struct Remote {
    pub url: Url,
    pub headers: Vec<(String, String)>,
    /// Which cookie jar to use (see `HttpPool`).
    pub client_key: String,
    pub allow_private: bool,
}

#[derive(Debug, Clone)]
pub enum Target {
    Remote(Remote),
    File(PathBuf),
    /// Subtitle track inside a local video.
    Embedded { video: PathBuf, index: usize },
}

#[derive(Default)]
struct UrlTable {
    ids: HashMap<String, usize>,
    urls: VecDeque<String>,
    /// Id of `urls[0]`; ids below it have been dropped.
    first: usize,
}

impl UrlTable {
    fn intern(&mut self, url: &str) -> usize {
        if let Some(id) = self.ids.get(url) {
            return *id;
        }
        if self.urls.len() >= MAX_URLS {
            if let Some(old) = self.urls.pop_front() {
                self.ids.remove(&old);
            }
            self.first += 1;
        }
        let id = self.first + self.urls.len();
        self.urls.push_back(url.to_string());
        self.ids.insert(url.to_string(), id);
        id
    }

    fn get(&self, id: usize) -> Option<&str> {
        self.urls.get(id.checked_sub(self.first)?).map(String::as_str)
    }
}

pub struct Stream {
    pub token: String,
    pub kind: Kind,
    pub target: Target,
    urls: Mutex<UrlTable>,
    used: Mutex<Instant>,
    pub probe: tokio::sync::OnceCell<Probe>,
}

impl Stream {
    pub fn intern(&self, url: &str) -> usize {
        self.urls.lock().unwrap_or_else(PoisonError::into_inner).intern(url)
    }

    pub fn url(&self, id: usize) -> Result<Url> {
        let table = self.urls.lock().unwrap_or_else(PoisonError::into_inner);
        table
            .get(id)
            .and_then(|u| Url::parse(u).ok())
            .ok_or_else(|| AppError::NotFound("This part of the stream has expired; start it again".into()))
    }

    pub fn remote(&self) -> Result<&Remote> {
        match &self.target {
            Target::Remote(r) => Ok(r),
            _ => Err(AppError::BadRequest("This token belongs to a local file".into())),
        }
    }

    fn idle(&self) -> Duration {
        self.used.lock().unwrap_or_else(PoisonError::into_inner).elapsed()
    }
}

#[derive(Default)]
pub struct Registry {
    streams: Mutex<HashMap<String, Arc<Stream>>>,
}

pub fn random_token() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 18]>())
}

impl Registry {
    pub fn register(&self, kind: Kind, target: Target) -> Arc<Stream> {
        let stream = Arc::new(Stream {
            token: random_token(),
            kind,
            target,
            urls: Mutex::default(),
            used: Mutex::new(Instant::now()),
            probe: tokio::sync::OnceCell::new(),
        });
        let mut map = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        if map.len() >= MAX_TOKENS {
            map.retain(|_, s| s.idle() < TOKEN_TTL);
            while map.len() >= MAX_TOKENS {
                let Some(oldest) = map.values().max_by_key(|s| s.idle()).map(|s| s.token.clone()) else { break };
                map.remove(&oldest);
            }
        }
        map.insert(stream.token.clone(), stream.clone());
        stream
    }

    pub fn get(&self, token: &str) -> Result<Arc<Stream>> {
        let map = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        let stream = map
            .get(token)
            .filter(|s| s.idle() < TOKEN_TTL)
            .cloned()
            .ok_or_else(|| AppError::NotFound("This stream link has expired; open the title again".into()))?;
        *stream.used.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        Ok(stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interned_urls_are_stable_and_bounded() {
        let mut t = UrlTable::default();
        let a = t.intern("https://a.test/0");
        assert_eq!(t.intern("https://a.test/0"), a);
        for i in 1..=MAX_URLS {
            t.intern(&format!("https://a.test/{i}"));
        }
        assert_eq!(t.get(a), None, "the oldest address is dropped");
        assert_eq!(t.get(MAX_URLS), Some(format!("https://a.test/{MAX_URLS}").as_str()));
        assert_eq!(t.urls.len(), MAX_URLS);
        assert_eq!(t.ids.len(), MAX_URLS);
    }

    #[test]
    fn unknown_tokens_are_rejected() {
        let r = Registry::default();
        assert!(r.get("nope").is_err());
        let s = r.register(Kind::Progressive, Target::File("x.mp4".into()));
        assert_eq!(r.get(&s.token).unwrap().token, s.token);
        assert_eq!(s.token.len(), 24);
    }
}
