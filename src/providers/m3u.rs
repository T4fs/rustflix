//! M3U/M3U8 playlists of channels or videos. A single HLS stream works too and shows up as one title.

use super::{
    Browse, Card, CatalogPage, Fetcher, HomeFeed, Location, MediaDetails, MediaProvider, MediaType, ResolvedStream, Shelf,
    StreamKind, genre_list, kind_from_url, paginate, sort_cards,
};
use crate::{
    error::{AppError, Result},
    proxy::image::hex_digest,
};
use async_trait::async_trait;
use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use url::Url;

const REFRESH: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub logo: Option<String>,
    pub group: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

/// `key="value"` pairs of an `#EXTINF` line.
fn attribute(line: &str, name: &str) -> Option<String> {
    let at = line.find(&format!("{name}=\""))? + name.len() + 2;
    let value = line[at..].split('"').next()?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// The title follows the first comma outside quotes.
fn title_of(line: &str) -> &str {
    let mut quoted = false;
    let comma = line.char_indices().find(|(_, c)| {
        quoted ^= *c == '"';
        *c == ',' && !quoted
    });
    comma.map_or("", |(i, _)| line[i + 1..].trim())
}

pub fn is_single_stream(text: &str) -> bool {
    text.contains("#EXT-X-TARGETDURATION") || text.contains("#EXT-X-STREAM-INF")
}

pub fn parse(text: &str, base: &Url) -> Vec<Entry> {
    if is_single_stream(text) {
        let title = base.host_str().unwrap_or("Stream").to_string();
        return vec![Entry { id: "stream".into(), title, logo: None, group: "Streams".into(), url: base.to_string(), headers: vec![] }];
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut info: Option<&str> = None;
    let mut group: Option<String> = None;
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("#EXTINF:") {
            info = Some(line);
        } else if let Some(g) = line.strip_prefix("#EXTGRP:") {
            group = Some(g.trim().to_string());
        } else if let Some(opt) = line.strip_prefix("#EXTVLCOPT:") {
            if let Some((k, v)) = opt.split_once('=') {
                match k.trim() {
                    "http-referrer" => headers.push(("referer".into(), v.trim().into())),
                    "http-user-agent" => headers.push(("user-agent".into(), v.trim().into())),
                    _ => {}
                }
            }
        } else if !line.starts_with('#') {
            let info = info.take().unwrap_or_default();
            // Some players append headers: `http://x/y.m3u8|User-Agent=abc&Referer=...`
            let (address, tail) = line.split_once('|').unwrap_or((line, ""));
            let mut headers = std::mem::take(&mut headers);
            headers.extend(url::form_urlencoded::parse(tail.as_bytes()).map(|(k, v)| (k.to_lowercase(), v.into_owned())));
            let Ok(url) = base.join(address) else { continue };
            if !matches!(url.scheme(), "http" | "https") {
                continue;
            }
            let name = Some(title_of(info)).filter(|t| !t.is_empty()).map(str::to_string);
            let file = url.path_segments().and_then(|mut s| s.next_back().map(str::to_string)).unwrap_or_default();
            let title = name.or_else(|| attribute(info, "tvg-name")).unwrap_or(file);
            let id = hex_digest(&[url.as_str(), &title])[..16].to_string();
            if seen.insert(id.clone()) {
                out.push(Entry {
                    id,
                    title,
                    logo: attribute(info, "tvg-logo"),
                    group: attribute(info, "group-title").or_else(|| group.clone()).unwrap_or_else(|| "Other".into()),
                    url: url.to_string(),
                    headers,
                });
            }
        }
    }
    out
}

type Loaded = Option<(Instant, Arc<Vec<Entry>>)>;

pub struct M3uProvider {
    fetcher: Fetcher,
    url: Url,
    /// A list of nothing but anime says so in its blueprint, because an address never tells.
    only: Option<MediaType>,
    entries: Mutex<Loaded>,
}

impl Entry {
    fn media_type(&self) -> MediaType {
        // VOD files are films; everything else is a channel.
        match kind_from_url(&self.url) {
            Some(StreamKind::File) if !self.url.ends_with(".ts") => MediaType::Movie,
            _ => MediaType::Tv,
        }
    }

    fn card(&self) -> Card {
        Card {
            id: self.id.clone(),
            title: self.title.clone(),
            poster: self.logo.clone(),
            media_type: self.media_type(),
            genres: vec![self.group.clone()],
            ..Card::default()
        }
    }
}

impl M3uProvider {
    pub fn new(fetcher: Fetcher, url: Url, only: Option<MediaType>) -> Self {
        Self { fetcher, url, only, entries: Mutex::new(None) }
    }

    fn card(&self, e: &Entry) -> Card {
        let card = e.card();
        Card { media_type: self.only.unwrap_or(card.media_type), ..card }
    }

    async fn load(&self) -> Result<Arc<Vec<Entry>>> {
        let mut slot = self.entries.lock().await;
        if let Some((_, list)) = slot.as_ref().filter(|(at, _)| at.elapsed() < REFRESH) {
            return Ok(list.clone());
        }
        let page = self.fetcher.get(&self.url, None).await?;
        if !page.body.trim_start_matches('\u{feff}').trim_start().starts_with("#EXTM3U") {
            return Err(AppError::Upstream("This address did not return an M3U playlist".into()));
        }
        let list = Arc::new(parse(&page.body, &page.url));
        *slot = Some((Instant::now(), list.clone()));
        Ok(list)
    }

    async fn find(&self, id: &str) -> Result<Entry> {
        let list = self.load().await?;
        list.iter().find(|e| e.id == id).cloned().ok_or_else(|| AppError::NotFound("No longer in the playlist".into()))
    }
}

#[async_trait]
impl MediaProvider for M3uProvider {
    fn lists_say_all(&self) -> bool {
        true
    }

    async fn home(&self) -> Result<HomeFeed> {
        let list = self.load().await?;
        let mut shelves: Vec<Shelf> = Vec::new();
        for e in list.iter() {
            match shelves.iter().position(|s| s.title == e.group) {
                Some(i) if shelves[i].items.len() < 40 => shelves[i].items.push(self.card(e)),
                None if shelves.len() < 10 => shelves.push(Shelf { title: e.group.clone(), items: vec![self.card(e)] }),
                _ => {}
            }
        }
        Ok(HomeFeed { shelves })
    }

    async fn catalog(&self, media_type: MediaType, page: u32) -> Result<CatalogPage> {
        self.browse(&Browse { media_type, page, ..Browse::default() }).await
    }

    async fn browse(&self, q: &Browse) -> Result<CatalogPage> {
        let all: Vec<Card> = self.load().await?.iter().map(|e| self.card(e)).filter(|c| c.media_type == q.media_type).collect();
        let genres = genre_list(&all);
        let wanted = |c: &Card| q.genre.as_ref().is_none_or(|g| c.genres.iter().any(|x| x.eq_ignore_ascii_case(g)));
        let mut items: Vec<Card> = all.into_iter().filter(wanted).collect();
        sort_cards(&mut items, q.sort.as_deref());
        Ok(CatalogPage { genres, ..paginate(items, q.page) })
    }

    async fn search(&self, query: &str, page: u32) -> Result<CatalogPage> {
        let q = query.to_lowercase();
        let list = self.load().await?;
        Ok(paginate(list.iter().filter(|e| e.title.to_lowercase().contains(&q)).map(|e| self.card(e)).collect(), page))
    }

    async fn details(&self, item_id: &str) -> Result<MediaDetails> {
        let entry = self.find(item_id).await?;
        let list = self.load().await?;
        let related = list.iter().filter(|e| e.group == entry.group && e.id != entry.id).take(12).map(|e| self.card(e)).collect();
        Ok(MediaDetails { card: self.card(&entry), related, ..MediaDetails::default() })
    }

    async fn resolve_streams(&self, item_id: &str, _episode: Option<&str>) -> Result<Vec<ResolvedStream>> {
        let e = self.find(item_id).await?;
        let kind = match kind_from_url(&e.url) {
            Some(k) => k,
            None => {
                let url = crate::net::parse_url(&e.url, self.fetcher.access.allow_private)?;
                self.fetcher.identify(&url, None).await?.unwrap_or(StreamKind::Hls)
            }
        };
        Ok(vec![ResolvedStream {
            label: e.group,
            kind,
            location: Location::Url(e.url),
            headers: e.headers,
            quality: None,
            audio: None,
            subtitles: Vec::new(),
        }])
    }

    fn media_types(&self) -> Vec<MediaType> {
        if let Some(t) = self.only {
            return vec![t];
        }
        let loaded = self.entries.try_lock().ok().and_then(|s| s.as_ref().map(|(_, l)| l.clone()));
        let mut types: Vec<MediaType> = loaded.map(|l| l.iter().map(Entry::media_type).collect()).unwrap_or_default();
        types.sort_unstable();
        types.dedup();
        if types.is_empty() { vec![MediaType::Movie, MediaType::Tv] } else { types }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_and_films() {
        let base = Url::parse("https://a.test/list/all.m3u").unwrap();
        let text = "#EXTM3U\n#EXTINF:-1 tvg-id=\"x\" tvg-logo=\"https://l.test/a,b.png\" group-title=\"News, World\",Channel, One\n\
                    #EXTVLCOPT:http-referrer=https://r.test/\nhttps://s.test/one.m3u8|User-Agent=VLC\n\
                    #EXTGRP:Films\n#EXTINF:120,Film\nfilm.mp4\nrtmp://no.test/x\n";
        let e = parse(text, &base);
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].title.as_str(), e[0].group.as_str()), ("Channel, One", "News, World"));
        assert_eq!(e[0].logo.as_deref(), Some("https://l.test/a,b.png"));
        assert_eq!(e[0].headers, [("referer".into(), "https://r.test/".into()), ("user-agent".into(), "VLC".to_string())]);
        assert_eq!(e[0].media_type(), MediaType::Tv);
        assert_eq!((e[1].url.as_str(), e[1].group.as_str(), e[1].media_type()), ("https://a.test/list/film.mp4", "Films", MediaType::Movie));
        assert!(e[1].headers.is_empty());
    }

    #[test]
    fn one_hls_stream_is_one_title() {
        let base = Url::parse("https://a.test/live.m3u8").unwrap();
        let e = parse("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nx.m3u8\n", &base);
        assert_eq!((e.len(), e[0].url.as_str()), (1, "https://a.test/live.m3u8"));
    }
}
