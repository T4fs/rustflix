//! Stremio add-ons: `manifest.json`, then `catalog`, `meta`, `stream` and `subtitles` resources.

use super::{
    Browse, Card, CatalogPage, Episode, Fetcher, HomeFeed, Location, MediaDetails, MediaProvider, MediaType, ResolvedStream,
    Shelf, StreamKind, SubtitleTrack,
    facts::{self, Facts},
    kind_from_url,
    rules::squeeze,
    site::{audio_kind, group_seasons, language_code, quality_label},
};
use crate::error::{AppError, Result};
use async_trait::async_trait;
use futures::future::join_all;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
use tokio::sync::OnceCell;
use url::Url;

const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~').remove(b':');

pub struct StremioProvider {
    fetcher: Fetcher,
    manifest_url: Url,
    manifest: OnceCell<Value>,
}

fn enc(s: &str) -> String {
    utf8_percent_encode(s, SEGMENT).to_string()
}

fn media_type(kind: &str, genres: &[String]) -> MediaType {
    match MediaType::parse(kind) {
        Some(MediaType::Tv) if genres.iter().any(|g| g.eq_ignore_ascii_case("anime")) => MediaType::Anime,
        Some(t) => t,
        None => MediaType::Movie,
    }
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Value::String(s) => vec![s.clone()],
        _ => Vec::new(),
    }
}

/// Item ids keep the add-on's type, which every later request needs: `movie|tt0111161`.
fn split_id(id: &str) -> Result<(&str, &str)> {
    id.split_once('|').ok_or_else(|| AppError::BadRequest("Not a Stremio item".into()))
}

fn card(meta: &Value, fallback_kind: &str) -> Option<Card> {
    let kind = meta["type"].as_str().unwrap_or(fallback_kind);
    let genres = strings(if meta["genres"].is_array() { &meta["genres"] } else { &meta["genre"] });
    let text = |k: &str| meta[k].as_str().map(str::to_string).filter(|s| !s.is_empty());
    let year = text("releaseInfo").or_else(|| text("year")).or_else(|| meta["year"].as_i64().map(|y| y.to_string()));
    Some(Card {
        id: format!("{kind}|{}", meta["id"].as_str()?),
        title: text("name")?,
        poster: text("poster"),
        backdrop: text("background"),
        year: year.and_then(|y| y.get(..4)?.parse().ok()),
        media_type: media_type(kind, &genres),
        rating: text("imdbRating"),
        synopsis: text("description"),
        genres,
        facts: Facts {
            status: text("status").and_then(|s| facts::status(&s)),
            season: text("released").and_then(|d| facts::season(&d)).map(|(name, _)| name),
            ..Facts::default()
        },
        ..Card::default()
    })
}

/// Does `extra` list this property, and is it mandatory?
fn extra(catalog: &Value, name: &str) -> (bool, bool) {
    let listed = catalog["extra"].as_array().and_then(|a| a.iter().find(|e| e["name"] == name));
    let short = |k: &str| strings(&catalog[k]).iter().any(|s| s == name);
    let required = listed.is_some_and(|e| e["isRequired"] == true) || short("extraRequired");
    (listed.is_some() || short("extraSupported") || required, required)
}

/// Turns add-on streams into playable ones. Torrents, YouTube and app links have no address a browser can play.
fn streams(list: &Value, subtitles: &[SubtitleTrack]) -> Vec<ResolvedStream> {
    let entries = list["streams"].as_array().map(Vec::as_slice).unwrap_or_default();
    entries
        .iter()
        .filter_map(|s| {
            let url = s["url"].as_str().filter(|u| u.starts_with("http"))?;
            let name = squeeze(s["name"].as_str().unwrap_or_default());
            let title = s["title"].as_str().or(s["description"].as_str()).unwrap_or_default();
            let line = squeeze(title.lines().next().unwrap_or_default());
            let label: String = [name.as_str(), line.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" • ");
            let headers = s["behaviorHints"]["proxyHeaders"]["request"].as_object();
            let own: Vec<SubtitleTrack> = s["subtitles"].as_array().into_iter().flatten().filter_map(subtitle).collect();
            let all = format!("{name} {title}");
            Some(ResolvedStream {
                label: if label.is_empty() { "Stream".into() } else { label.chars().take(60).collect() },
                kind: kind_from_url(url).unwrap_or(StreamKind::File),
                location: Location::Url(url.to_string()),
                headers: headers
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect(),
                quality: quality_label(&all),
                audio: audio_kind(&all),
                subtitles: if own.is_empty() { subtitles.to_vec() } else { own },
            })
        })
        .collect()
}

fn subtitle(s: &Value) -> Option<SubtitleTrack> {
    let lang = s["lang"].as_str().unwrap_or("Subtitles").to_string();
    let url = s["url"].as_str()?.to_string();
    Some(SubtitleTrack { language: language_code(&lang), label: lang, location: Location::Url(url) })
}

impl StremioProvider {
    pub fn new(fetcher: Fetcher, manifest_url: Url) -> Self {
        Self { fetcher, manifest_url, manifest: OnceCell::new() }
    }

    async fn manifest(&self) -> Result<&Value> {
        self.manifest
            .get_or_try_init(|| async {
                let v = self.fetcher.json(&self.manifest_url).await?;
                if v["resources"].is_array() { Ok(v) } else { Err(AppError::Upstream("This is not a Stremio manifest".into())) }
            })
            .await
    }

    fn url(&self, path: &str) -> Result<Url> {
        // Configured add-ons keep their settings in the path before `manifest.json`.
        self.manifest_url.join(path).map_err(|_| AppError::BadRequest("Bad add-on address".into()))
    }

    /// Whether the add-on declares `resource` for this type and id.
    fn offers(manifest: &Value, resource: &str, kind: &str, id: &str) -> bool {
        let allowed = |list: &Value, x: &str, prefix: bool| {
            let l = strings(list);
            l.is_empty() || l.iter().any(|e| if prefix { x.starts_with(e.as_str()) } else { e == x })
        };
        manifest["resources"].as_array().into_iter().flatten().any(|r| match r {
            Value::String(s) => s == resource && allowed(&manifest["types"], kind, false) && allowed(&manifest["idPrefixes"], id, true),
            o => o["name"] == resource && allowed(&o["types"], kind, false) && allowed(&o["idPrefixes"], id, true),
        })
    }

    async fn catalog_items(&self, catalog: &Value, extras: &[(&str, String)]) -> Result<Vec<Card>> {
        let (kind, id) = (catalog["type"].as_str().unwrap_or("movie"), catalog["id"].as_str().unwrap_or_default());
        let mut path = format!("catalog/{}/{}", enc(kind), enc(id));
        if !extras.is_empty() {
            let list: Vec<String> = extras.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect();
            path.push('/');
            path.push_str(&list.join("&"));
        }
        let v = self.fetcher.json(&self.url(&format!("{path}.json"))?).await?;
        Ok(v["metas"].as_array().into_iter().flatten().filter_map(|m| card(m, kind)).collect())
    }

    async fn catalogs(&self) -> Result<Vec<Value>> {
        Ok(self.manifest().await?["catalogs"].as_array().cloned().unwrap_or_default())
    }

    async fn stream_list(&self, kind: &str, video: &str) -> Result<Vec<ResolvedStream>> {
        let manifest = self.manifest().await?;
        if !Self::offers(manifest, "stream", kind, video) {
            return Ok(Vec::new());
        }
        let mut subs = Vec::new();
        if Self::offers(manifest, "subtitles", kind, video) {
            let url = self.url(&format!("subtitles/{}/{}.json", enc(kind), enc(video)))?;
            if let Ok(v) = self.fetcher.json(&url).await {
                subs = v["subtitles"].as_array().into_iter().flatten().filter_map(subtitle).take(40).collect();
            }
        }
        let v = self.fetcher.json(&self.url(&format!("stream/{}/{}.json", enc(kind), enc(video)))?).await?;
        Ok(streams(&v, &subs))
    }
}

#[async_trait]
impl MediaProvider for StremioProvider {
    async fn home(&self) -> Result<HomeFeed> {
        let catalogs = self.catalogs().await?;
        let open = catalogs.iter().filter(|c| !["search", "genre"].iter().any(|e| extra(c, e).1)).take(8);
        let results = join_all(open.map(|c| async move { (c, self.catalog_items(c, &[]).await) })).await;
        let mut shelves = Vec::new();
        let mut failure = None;
        for (c, result) in results {
            match result {
                Ok(mut items) if !items.is_empty() => {
                    items.truncate(40);
                    let kind = match media_type(c["type"].as_str().unwrap_or_default(), &[]) {
                        MediaType::Movie => "Movies",
                        _ => "Series",
                    };
                    let name = c["name"].as_str().unwrap_or_default();
                    shelves.push(Shelf { title: if name.is_empty() { kind.into() } else { format!("{name} {kind}") }, items });
                }
                Ok(_) => {}
                Err(e) => failure = Some(e),
            }
        }
        match failure {
            Some(e) if shelves.is_empty() => Err(e),
            _ => Ok(HomeFeed { shelves }),
        }
    }

    async fn catalog(&self, media_type: MediaType, page: u32) -> Result<CatalogPage> {
        self.browse(&Browse { media_type, page, ..Browse::default() }).await
    }

    async fn browse(&self, q: &Browse) -> Result<CatalogPage> {
        let catalogs = self.catalogs().await?;
        let wants = |c: &&Value| {
            let kind = c["type"].as_str().unwrap_or_default();
            let anime = c["id"].as_str().is_some_and(|i| i.contains("anime")) || kind == "anime";
            let of_type = match q.media_type {
                MediaType::Anime => anime,
                t => !anime && MediaType::parse(kind) == Some(t),
            };
            of_type && !extra(c, "search").1 && (!extra(c, "genre").1 || q.genre.is_some())
        };
        // With a genre chosen, prefer a catalog that can filter by it.
        let matching: Vec<&Value> = catalogs.iter().filter(wants).collect();
        let Some(catalog) = matching.iter().find(|c| q.genre.is_none() || extra(c, "genre").0).or(matching.first()) else {
            return Ok(CatalogPage { page: q.page, ..CatalogPage::default() });
        };
        let mut extras = Vec::new();
        if let Some(g) = q.genre.as_ref().filter(|_| extra(catalog, "genre").0) {
            extras.push(("genre", g.clone()));
        }
        let can_skip = extra(catalog, "skip").0;
        if q.page > 1 && can_skip {
            // Add-ons serve pages of 100.
            extras.push(("skip", ((q.page - 1) * 100).to_string()));
        }
        let mut items = self.catalog_items(catalog, &extras).await?;
        super::sort_cards(&mut items, q.sort.as_deref());
        let listed = catalog["extra"].as_array().and_then(|a| a.iter().find(|e| e["name"] == "genre"));
        let mut genres = listed.map(|e| strings(&e["options"])).unwrap_or_default();
        if genres.is_empty() {
            genres = strings(&catalog["genres"]);
        }
        let result = if can_skip {
            CatalogPage { has_more: items.len() >= 50, items, page: q.page, genres: Vec::new() }
        } else {
            super::paginate(items, q.page)
        };
        Ok(CatalogPage { genres, ..result })
    }

    async fn search(&self, query: &str, page: u32) -> Result<CatalogPage> {
        let catalogs = self.catalogs().await?;
        let searchable: Vec<&Value> = catalogs.iter().filter(|c| extra(c, "search").0).take(6).collect();
        if searchable.is_empty() {
            return Err(AppError::Unsupported("This add-on has no search".into()));
        }
        let extras = [("search", query.to_string())];
        let results = join_all(searchable.iter().map(|c| self.catalog_items(c, &extras))).await;
        let mut items: Vec<Card> = Vec::new();
        for c in results.into_iter().flatten().flatten() {
            if !items.iter().any(|x| x.id == c.id) {
                items.push(c);
            }
        }
        Ok(super::paginate(items, page))
    }

    async fn details(&self, item_id: &str) -> Result<MediaDetails> {
        let (kind, id) = split_id(item_id)?;
        if !Self::offers(self.manifest().await?, "meta", kind, id) {
            return Err(AppError::Unsupported("This add-on has no title pages".into()));
        }
        let v = self.fetcher.json(&self.url(&format!("meta/{}/{}.json", enc(kind), enc(id)))?).await?;
        let meta = &v["meta"];
        let card = card(meta, kind).ok_or_else(|| AppError::NotFound("The add-on does not know this title".into()))?;
        let episodes = meta["videos"].as_array().into_iter().flatten().enumerate().filter_map(|(i, v)| {
            let number = v["episode"].as_i64().or(v["number"].as_i64()).unwrap_or(i as i64 + 1) as i32;
            let title = v["title"].as_str().or(v["name"].as_str()).map(str::to_string);
            let thumbnail = v["thumbnail"].as_str().map(str::to_string);
            Some((v["season"].as_i64().unwrap_or(1) as i32, Episode { id: v["id"].as_str()?.to_string(), number, title, thumbnail }))
        });
        let mut seasons = group_seasons(episodes.collect());
        // Specials go last, so the first season is what opens.
        seasons.sort_by_key(|s| if s.number == 0 { i32::MAX } else { s.number });
        // A film lists itself as its only video.
        if kind == "movie" && seasons.iter().map(|s| s.episodes.len()).sum::<usize>() <= 1 {
            seasons.clear();
        }
        Ok(MediaDetails { cast: strings(&meta["cast"]).into_iter().take(12).collect(), card, seasons, related: Vec::new() })
    }

    async fn resolve_streams(&self, item_id: &str, episode_id: Option<&str>) -> Result<Vec<ResolvedStream>> {
        let (kind, id) = split_id(item_id)?;
        self.stream_list(kind, episode_id.filter(|e| !e.is_empty()).unwrap_or(id)).await
    }

    async fn streams_for_foreign(&self, kind: &str, video_id: &str) -> Result<Vec<ResolvedStream>> {
        self.stream_list(kind, video_id).await
    }

    fn media_types(&self) -> Vec<MediaType> {
        let types = self.manifest.get().map(|m| strings(&m["types"])).unwrap_or_default();
        let mut out: Vec<MediaType> = types.iter().filter_map(|t| MediaType::parse(t)).collect();
        out.sort_unstable();
        out.dedup();
        if out.is_empty() { vec![MediaType::Movie, MediaType::Tv] } else { out }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_streams_a_browser_can_play() {
        let v = json!({"streams": [
            {"infoHash": "abc", "title": "torrent"},
            {"ytId": "x"},
            {"name": "Server", "title": "1080p Dub\nmore", "url": "https://a.test/x.m3u8",
             "behaviorHints": {"proxyHeaders": {"request": {"Referer": "https://r.test"}}},
             "subtitles": [{"url": "https://a.test/en.srt", "lang": "eng"}]}
        ]});
        let s = streams(&v, &[]);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].label.as_str(), s[0].quality.as_deref(), s[0].kind), ("Server • 1080p Dub", Some("1080p"), StreamKind::Hls));
        assert_eq!(s[0].headers, [("Referer".to_string(), "https://r.test".to_string())]);
        assert_eq!(s[0].subtitles[0].language.as_deref(), Some("en"));
        assert!(s[0].audio.is_some());
    }

    #[test]
    fn declared_resources() {
        let m = json!({"types": ["movie"], "idPrefixes": ["tt"], "resources": ["catalog", {"name": "stream", "types": ["series"], "idPrefixes": ["kitsu:"]}]});
        assert!(StremioProvider::offers(&m, "catalog", "movie", "tt1"));
        assert!(!StremioProvider::offers(&m, "catalog", "movie", "kitsu:1"));
        assert!(StremioProvider::offers(&m, "stream", "series", "kitsu:1:2"));
        assert!(!StremioProvider::offers(&m, "stream", "movie", "tt1"));
    }

    #[test]
    fn extras_in_both_notations() {
        assert_eq!(extra(&json!({"extra": [{"name": "search", "isRequired": true}]}), "search"), (true, true));
        assert_eq!(extra(&json!({"extraSupported": ["skip"]}), "skip"), (true, false));
        assert_eq!(extra(&json!({}), "skip"), (false, false));
    }

    #[test]
    fn cards() {
        let c = card(&json!({"id": "tt1", "type": "series", "name": "X", "releaseInfo": "2001-2005", "genres": ["Anime"]}), "movie").unwrap();
        assert_eq!((c.id.as_str(), c.year, c.media_type), ("series|tt1", Some(2001), MediaType::Anime));
        assert!(split_id("tt1").is_err());
    }
}
