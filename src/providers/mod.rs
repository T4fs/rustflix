//! The contract every source compiles down to, whatever it is underneath.

pub mod blueprint;
pub mod documents;
pub mod facts;
pub mod inspect;
pub mod local;
pub mod m3u;
pub mod rules;
pub mod seasons;
pub mod site;
pub mod stremio;
pub mod tmdb;

use crate::{
    db::ConnectionRow,
    error::{AppError, Result},
    net::{check_url, read_rest},
    proxy::image::{BACKDROP_WIDTH, POSTER_WIDTH},
    state::{Access, App},
};
use async_trait::async_trait;
use axum::http::header;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use url::Url;

const MAX_PAGE: usize = 12 * 1024 * 1024;
pub const PAGE_SIZE: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MediaType {
    #[default]
    Movie,
    Tv,
    Anime,
}

impl MediaType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Tv => "tv",
            Self::Anime => "anime",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "movie" | "movies" | "film" | "films" => Some(Self::Movie),
            "tv" | "series" | "show" | "shows" | "tvshow" | "tvseries" | "tv-shows" | "channel" => Some(Self::Tv),
            "anime" => Some(Self::Anime),
            _ => None,
        }
    }

    /// Guesses from words in a link such as `/tv-shows/some-title`.
    pub fn from_path(path: &str) -> Option<Self> {
        let lower = path.to_lowercase();
        let has = |words: &[&str]| lower.split(|c: char| !c.is_alphanumeric()).any(|w| words.contains(&w));
        if has(&["anime"]) {
            Some(Self::Anime)
        } else if has(&["tv", "series", "show", "shows", "tvshow", "tvshows", "season", "episode"]) {
            Some(Self::Tv)
        } else if has(&["movie", "movies", "film", "films"]) {
            Some(Self::Movie)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub id: String,
    pub title: String,
    /// Upstream address, or a local `/api/...` path. Signed proxy paths are filled in by [`present`].
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub year: Option<i32>,
    pub media_type: MediaType,
    pub badge: Option<String>,
    pub rating: Option<String>,
    pub synopsis: Option<String>,
    pub genres: Vec<String>,
    pub source_id: String,
    pub source_name: String,
    #[serde(skip_serializing_if = "facts::Facts::is_empty")]
    pub facts: facts::Facts,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Card>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HomeFeed {
    pub shelves: Vec<Shelf>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub items: Vec<Card>,
    pub page: u32,
    pub has_more: bool,
    /// Genres that can be asked for; empty when the source has no such list.
    #[serde(default)]
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Episode {
    pub id: String,
    pub number: i32,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Season {
    pub number: i32,
    pub title: String,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaDetails {
    #[serde(flatten)]
    pub card: Card,
    pub cast: Vec<String>,
    pub seasons: Vec<Season>,
    pub related: Vec<Card>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamKind {
    Hls,
    Dash,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioKind {
    Sub,
    Dub,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Location {
    Url(String),
    File(PathBuf),
    /// Track number inside a local video.
    Embedded { video: PathBuf, index: usize },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubtitleTrack {
    pub label: String,
    pub language: Option<String>,
    pub location: Location,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedStream {
    pub label: String,
    pub kind: StreamKind,
    pub location: Location,
    pub headers: Vec<(String, String)>,
    pub quality: Option<String>,
    pub audio: Option<AudioKind>,
    pub subtitles: Vec<SubtitleTrack>,
}

/// What the catalog page asks for. Sources without genre or sort support get the page filtered afterwards.
#[derive(Debug, Clone, Default)]
pub struct Browse {
    pub media_type: MediaType,
    pub page: u32,
    pub genre: Option<String>,
    pub sort: Option<String>,
}

#[async_trait]
pub trait MediaProvider: Send + Sync {
    async fn home(&self) -> Result<HomeFeed>;
    async fn catalog(&self, media_type: MediaType, page: u32) -> Result<CatalogPage>;
    async fn search(&self, query: &str, page: u32) -> Result<CatalogPage>;
    async fn details(&self, item_id: &str) -> Result<MediaDetails>;
    async fn resolve_streams(&self, item_id: &str, episode_id: Option<&str>) -> Result<Vec<ResolvedStream>>;

    /// `catalog` with genre and sort order. The default narrows down the one page the source returned.
    async fn browse(&self, q: &Browse) -> Result<CatalogPage> {
        let mut page = self.catalog(q.media_type, q.page).await?;
        if let Some(g) = &q.genre {
            page.items.retain(|c| c.genres.iter().any(|x| x.eq_ignore_ascii_case(g)));
        }
        sort_cards(&mut page.items, q.sort.as_deref());
        Ok(page)
    }

    /// Extra streams another source can offer for an item of the same ID space (Stremio's `tt...` ids).
    async fn streams_for_foreign(&self, _kind: &str, _video_id: &str) -> Result<Vec<ResolvedStream>> {
        Ok(Vec::new())
    }

    fn media_types(&self) -> Vec<MediaType>;

    /// Whether the page of a title can only be read with a whole browser. Those are not read ahead.
    fn needs_browser(&self) -> bool {
        false
    }

    /// Whether the lists already say everything there is to know about a title, so that its page need not be read.
    fn lists_say_all(&self) -> bool {
        false
    }
}

pub fn sort_cards(items: &mut [Card], sort: Option<&str>) {
    match sort {
        Some("title") => items.sort_by_key(|c| c.title.to_lowercase()),
        Some("year") => items.sort_by_key(|c| std::cmp::Reverse(c.year.unwrap_or(0))),
        _ => {}
    }
}

/// Cuts page `page` (1-based) out of a complete list.
pub fn paginate(items: Vec<Card>, page: u32) -> CatalogPage {
    let skip = (page.max(1) as usize - 1) * PAGE_SIZE;
    let has_more = items.len() > skip + PAGE_SIZE;
    CatalogPage { items: items.into_iter().skip(skip).take(PAGE_SIZE).collect(), page: page.max(1), has_more, genres: Vec::new() }
}

/// Sorted distinct genres, for the filter bar.
pub fn genre_list(items: &[Card]) -> Vec<String> {
    let mut all: Vec<String> = items.iter().flat_map(|c| c.genres.iter().cloned()).filter(|g| !g.is_empty()).collect();
    all.sort_by_key(|g| g.to_lowercase());
    all.dedup_by_key(|g| g.to_lowercase());
    all.truncate(80);
    all
}

/// Fetches pages for one connection with its headers, cookies and LAN permission.
#[derive(Clone)]
pub struct Fetcher {
    pub app: App,
    pub source: String,
    pub access: Access,
}

pub struct Page {
    /// After redirects.
    pub url: Url,
    pub content_type: String,
    pub body: String,
}

/// What an address turned out to be.
pub enum Found {
    Video(StreamKind),
    Page(Page),
}

impl Fetcher {
    async fn send(&self, url: &Url, referer: Option<&Url>) -> Result<reqwest::Response> {
        check_url(url, self.access.allow_private)?;
        let client = self.app.http.client(&self.source, self.access.allow_private)?;
        let mut req = client
            .get(url.clone())
            .timeout(Duration::from_secs(20))
            .header(header::ACCEPT, "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8")
            .header(header::ACCEPT_LANGUAGE, "en-US,en;q=0.9");
        let mut has_referer = false;
        for (k, v) in self.access.headers_for(url) {
            has_referer |= k.eq_ignore_ascii_case("referer");
            req = req.header(k, v);
        }
        if let Some(r) = referer.filter(|_| !has_referer) {
            req = req.header(header::REFERER, r.as_str());
        }
        let again = req.try_clone();
        let mut resp = req.send().await?;
        let challenge = |r: &reqwest::Response| r.headers().get("cf-mitigated").is_some();
        // A busy site often answers a moment later.
        if matches!(resp.status().as_u16(), 429 | 500 | 502..=504) && !challenge(&resp) && let Some(again) = again {
            tokio::time::sleep(Duration::from_millis(800)).await;
            resp = again.send().await?;
        }
        let status = resp.status();
        if !status.is_success() {
            let challenge = challenge(&resp);
            return Err(AppError::Upstream(if challenge {
                "This site shows a browser check to automated visitors, so it cannot be connected".into()
            } else {
                format!("The site answered with an error ({}) for {}", status.as_u16(), url.path())
            }));
        }
        Ok(resp)
    }

    async fn read(start: Vec<u8>, resp: reqwest::Response) -> Result<Page> {
        let url = resp.url().clone();
        let content_type =
            resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let bytes = read_rest(start, resp, MAX_PAGE).await?;
        let charset = content_type.split("charset=").nth(1).map(|c| c.trim_matches(['"', ' ', ';']));
        let body = match charset.and_then(|c| encoding_rs::Encoding::for_label(c.as_bytes())) {
            Some(enc) => enc.decode(&bytes).0.into_owned(),
            None => String::from_utf8_lossy(&bytes).into_owned(),
        };
        Ok(Page { url, content_type, body })
    }

    pub async fn get(&self, url: &Url, referer: Option<&Url>) -> Result<Page> {
        Self::read(Vec::new(), self.send(url, referer).await?).await
    }

    /// Tells from headers and the first bytes whether an answer is a video. `None` means an ordinary page.
    async fn kind_of(resp: &mut reqwest::Response) -> Result<(Option<StreamKind>, Vec<u8>)> {
        if let Some(kind) = kind_from_url(resp.url().as_str()) {
            return Ok((Some(kind), Vec::new()));
        }
        let mime = resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_lowercase();
        let start = resp.chunk().await?.unwrap_or_default().to_vec();
        Ok((identify_bytes(&mime, &start), start))
    }

    /// Finds out whether an address without a telling name is a video. `None` means an ordinary page.
    pub async fn identify(&self, url: &Url, referer: Option<&Url>) -> Result<Option<StreamKind>> {
        if let Some(kind) = kind_from_url(url.as_str()) {
            return Ok(Some(kind));
        }
        Ok(Self::kind_of(&mut self.send(url, referer).await?).await?.0)
    }

    /// Opens an address that may be a page or the video itself, with a single request.
    pub async fn open(&self, url: &Url, referer: Option<&Url>) -> Result<Found> {
        if let Some(kind) = kind_from_url(url.as_str()) {
            return Ok(Found::Video(kind));
        }
        let mut resp = self.send(url, referer).await?;
        Ok(match Self::kind_of(&mut resp).await? {
            (Some(kind), _) => Found::Video(kind),
            (None, start) => Found::Page(Self::read(start, resp).await?),
        })
    }

    pub async fn json(&self, url: &Url) -> Result<serde_json::Value> {
        let page = self.get(url, None).await?;
        serde_json::from_str(page.body.trim_start_matches('\u{feff}'))
            .map_err(|_| AppError::Upstream(format!("{} did not return JSON", url.path())))
    }
}

fn identify_bytes(mime: &str, start: &[u8]) -> Option<StreamKind> {
    let text = String::from_utf8_lossy(&start[..start.len().min(512)]);
    if mime.contains("mpegurl") || text.trim_start_matches('\u{feff}').trim_start().starts_with("#EXTM3U") {
        Some(StreamKind::Hls)
    } else if mime.contains("dash+xml") {
        Some(StreamKind::Dash)
    } else if mime.starts_with("video/") || mime.starts_with("audio/") || start.get(4..8) == Some(b"ftyp") || start.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        Some(StreamKind::File)
    } else {
        None
    }
}

/// Built providers, so blueprints are not parsed again on every request.
#[derive(Default)]
pub struct ProviderCache {
    map: Mutex<HashMap<String, Arc<dyn MediaProvider>>>,
}

impl ProviderCache {
    pub fn forget(&self, source: &str) {
        self.map.lock().unwrap_or_else(PoisonError::into_inner).remove(source);
    }
}

/// Builds the provider for a connection's kind: `site`, `stremio` or `m3u`.
pub fn build(app: &App, row: &ConnectionRow) -> Result<Arc<dyn MediaProvider>> {
    let source = row.source_id();
    let fetcher = Fetcher { app: app.clone(), access: app.access_for(&source), source };
    build_with(fetcher, &row.kind, &row.base_url, &row.blueprint)
}

pub fn build_with(fetcher: Fetcher, kind: &str, base_url: &str, blueprint: &serde_json::Value) -> Result<Arc<dyn MediaProvider>> {
    let base = crate::net::parse_url(base_url, fetcher.access.allow_private)?;
    Ok(match kind {
        "stremio" => Arc::new(stremio::StremioProvider::new(fetcher, base)),
        "m3u" => {
            let only = blueprint["media_types"].as_array().filter(|t| t.len() == 1 && t[0] == "anime").map(|_| MediaType::Anime);
            Arc::new(m3u::M3uProvider::new(fetcher, base, only))
        }
        "site" => {
            let bp: blueprint::Blueprint = serde_json::from_value(blueprint.clone())
                .map_err(|e| AppError::BadRequest(format!("The blueprint is not valid: {e}")))?;
            bp.validate()?;
            Arc::new(site::SiteProvider::new(fetcher, bp)?)
        }
        other => return Err(AppError::BadRequest(format!("Unknown connection type: {other}"))),
    })
}

/// Looks a source up by id (`conn-3`, `local-1`). Disabled connections are not found.
pub fn provider(app: &App, source: &str) -> Result<Arc<dyn MediaProvider>> {
    if let Some(p) = app.providers.map.lock().unwrap_or_else(PoisonError::into_inner).get(source) {
        return Ok(p.clone());
    }
    let missing = || AppError::NotFound("This source is no longer connected".into());
    let built: Arc<dyn MediaProvider> = match source.split_once('-') {
        Some(("conn", id)) => {
            let row = app.db.connection(id.parse().map_err(|_| missing())?)?;
            if !row.enabled {
                return Err(AppError::NotFound(format!("{} is turned off in Settings", row.name)));
            }
            build(app, &row)?
        }
        Some(("local", id)) => {
            let library = app.db.library(id.parse().map_err(|_| missing())?)?;
            Arc::new(local::LocalProvider::new(app.clone(), library))
        }
        _ => return Err(missing()),
    };
    app.providers.map.lock().unwrap_or_else(PoisonError::into_inner).insert(source.to_string(), built.clone());
    Ok(built)
}

#[derive(Debug, Clone, Serialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub media_types: Vec<MediaType>,
}

/// Every enabled source: connections by priority, then local folders.
pub fn sources(app: &App) -> Result<Vec<Source>> {
    let mut out = Vec::new();
    for c in app.db.connections()?.into_iter().filter(|c| c.enabled) {
        // A connection with a broken blueprint must not take the others down.
        if let Ok(p) = provider(app, &c.source_id()) {
            out.push(Source { id: c.source_id(), name: c.name, kind: c.kind, media_types: p.media_types() });
        }
    }
    for l in app.db.libraries()? {
        let id = format!("local-{}", l.id);
        let media_types = provider(app, &id).map(|p| p.media_types()).unwrap_or_default();
        out.push(Source { id, name: l.name, kind: "local".into(), media_types });
    }
    Ok(out)
}

fn present_image(app: &App, source: &str, image: &mut Option<String>, width: u32) {
    *image = image.take().filter(|u| !u.is_empty()).and_then(|u| {
        if u.starts_with("/api/") {
            return Some(u);
        }
        Url::parse(&u).ok().filter(|p| matches!(p.scheme(), "http" | "https"))?;
        Some(app.signer.image_path(&u, source, width))
    });
}

/// Fills in the source and swaps upstream picture addresses for signed local ones.
pub fn present(app: &App, source_id: &str, source_name: &str, card: &mut Card) {
    card.source_id = source_id.to_string();
    card.source_name = source_name.to_string();
    present_image(app, source_id, &mut card.poster, POSTER_WIDTH);
    present_image(app, source_id, &mut card.backdrop, BACKDROP_WIDTH);
}

pub fn present_details(app: &App, source_id: &str, source_name: &str, d: &mut MediaDetails) {
    present(app, source_id, source_name, &mut d.card);
    for c in &mut d.related {
        present(app, source_id, source_name, c);
    }
    for e in d.seasons.iter_mut().flat_map(|s| s.episodes.iter_mut()) {
        present_image(app, source_id, &mut e.thumbnail, POSTER_WIDTH);
    }
}

/// Guesses the stream type from an address; `None` when only the server can tell.
pub fn kind_from_url(url: &str) -> Option<StreamKind> {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    if path.ends_with(".m3u8") || path.ends_with(".m3u") {
        Some(StreamKind::Hls)
    } else if path.ends_with(".mpd") {
        Some(StreamKind::Dash)
    } else if [".mp4", ".m4v", ".mov", ".mkv", ".webm", ".avi", ".ts"].iter().any(|e| path.ends_with(e)) {
        Some(StreamKind::File)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_types_from_words_and_paths() {
        assert_eq!(MediaType::parse("Series"), Some(MediaType::Tv));
        assert_eq!(MediaType::from_path("/tv-shows/x"), Some(MediaType::Tv));
        assert_eq!(MediaType::from_path("/anime/movie-1"), Some(MediaType::Anime));
        assert_eq!(MediaType::from_path("/film/1"), Some(MediaType::Movie));
        assert_eq!(MediaType::from_path("/watch/showdown"), None);
    }

    #[test]
    fn pages_and_genres() {
        let items: Vec<Card> = (0..50)
            .map(|i| Card { id: i.to_string(), genres: vec![if i % 2 == 0 { "Drama" } else { "action" }.into()], ..Card::default() })
            .collect();
        assert_eq!(genre_list(&items), ["action", "Drama"]);
        let p = paginate(items.clone(), 3);
        assert_eq!((p.items.len(), p.has_more, p.items[0].id.as_str()), (2, false, "48"));
        assert!(paginate(items, 1).has_more);
    }

    #[test]
    fn stream_kinds() {
        assert_eq!(kind_from_url("https://a/x.M3U8?t=1"), Some(StreamKind::Hls));
        assert_eq!(kind_from_url("https://a/x.mp4#t"), Some(StreamKind::File));
        assert_eq!(kind_from_url("https://a/play?file=x.mp4"), None);
    }
}
