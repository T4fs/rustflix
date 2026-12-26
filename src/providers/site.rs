//! Runs a [`Blueprint`]: list pages, title pages and stream lookup for one website or JSON API.

use super::{
    AudioKind, CatalogPage, Card, Episode, Fetcher, Found, HomeFeed, Location, MediaDetails, MediaProvider, MediaType, Page,
    ResolvedStream, Season, Shelf, StreamKind, SubtitleTrack,
    blueprint::{Blueprint, CatalogTemplate, Resolver, fill},
    documents::{DocKind, Document, selector, sveltekit_url},
    facts::{self, Facts},
    kind_from_url,
    rules::{Node, Rule, regex, squeeze},
};
use crate::error::{AppError, Result};
use async_trait::async_trait;
use futures::future::join_all;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
    time::Duration,
};
use tokio::time::{Instant, timeout_at};
use tracing::debug;
use url::Url;

/// Pages visited while looking for a stream: the watch page and the players nested in it.
const MAX_HOPS: usize = 12;
/// Embedded players opened at the same time.
const AT_ONCE: usize = 4;
/// Players that have not answered by then are left out.
const CRAWL_LIMIT: Duration = Duration::from_secs(20);
const MAX_CARDS: usize = 120;

pub struct SiteProvider {
    fetcher: Fetcher,
    bp: Blueprint,
    base: Url,
}

static HEADINGS: LazyLock<Selector> =
    LazyLock::new(|| selector(r#"h1, h2, h3, h4, [class*="heading"], [class*="section-title"], [class*="block-title"]"#));

/// Media entry discovered inside a page or script, together with nearby inline metadata if present.
struct ScannedMedia {
    url: String,
    label: Option<String>,
    audio: Option<AudioKind>,
    headers: Vec<(String, String)>,
}

fn char_boundary_before(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Extracts per-stream `headers:{Origin,Referer}`, `server:"..."`, and `track:"..."` declared near a stream URL.
fn inline_stream_context(clean: &str, match_start: usize, page: &Url) -> (Option<String>, Option<AudioKind>, Vec<(String, String)>) {
    static SERVER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b["']?server["']?\s*:\s*["']([^"']+)["']"#).expect("valid pattern"));
    static TRACK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b["']?track["']?\s*:\s*["'](ssub|sub|dub)["']"#).expect("valid pattern"));
    static HEADERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b["']?headers["']?\s*:\s*\{([^}]*)\}"#).expect("valid pattern"));
    static ORIGIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b["']?origin["']?\s*:\s*["'](https?://[^"'\s}]+)["']"#).expect("valid pattern"));
    static REFERER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b["']?referer["']?\s*:\s*["'](https?://[^"'\s}]+)["']"#).expect("valid pattern"));

    let win_start = char_boundary_before(clean, match_start.saturating_sub(1000));
    let near = &clean[win_start..match_start];
    let scope_start = near.rfind("server:").or_else(|| near.rfind("\"server\":")).unwrap_or(0);
    let scope = &near[scope_start..];

    let label = SERVER.captures_iter(scope).last().map(|c| c[1].trim().to_string()).filter(|s| !s.is_empty());
    let track_win = &clean[char_boundary_before(clean, match_start.saturating_sub(32_000))..match_start];
    let audio = TRACK
        .captures_iter(track_win)
        .last()
        .and_then(|c| if c[1].eq_ignore_ascii_case("ssub") { Some(AudioKind::Sub) } else { audio_kind(&c[1]) });

    let mut headers = Vec::new();
    if let Some(h) = HEADERS.captures_iter(scope).last() {
        let block = &h[1];
        if let Some(o) = ORIGIN.captures(block).and_then(|c| Url::parse(&c[1]).ok()) {
            headers.push(("origin".into(), o.origin().ascii_serialization()));
        }
        if let Some(r) = REFERER.captures(block).and_then(|c| Url::parse(&c[1]).ok()) {
            headers.push(("referer".into(), r.to_string()));
        }
    }
    if !headers.iter().any(|(k, _)| k == "referer") {
        headers.push(("referer".into(), page.to_string()));
    }
    (label, audio, headers)
}

fn inline_subtitle_label(clean: &str, match_start: usize) -> Option<String> {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b["']?label["']?\s*:\s*["']([^"']+)["']"#).expect("valid pattern"));
    static LANG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b["']?(?:language|lang)["']?\s*:\s*["']([^"']+)["']"#).expect("valid pattern"));
    let win_start = char_boundary_before(clean, match_start.saturating_sub(250));
    let near = &clean[win_start..match_start];
    let scope = &near[near.rfind('{').unwrap_or(0)..];
    LABEL
        .captures(scope)
        .or_else(|| LANG.captures(scope))
        .map(|c| c[1].trim().to_string())
        .filter(|s| !s.is_empty())
}

fn scan_media_details(text: &str, page: &Url) -> (Vec<ScannedMedia>, Vec<(String, Option<String>)>) {
    static MEDIA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)((?:https?:)?//[^\s"'<>\\()]+?|["'(]/[^\s"'<>\\()]+?)\.(m3u8|mpd|mp4|m4v|vtt|srt)((?:\?[^\s"'<>\\()]*)?)"#)
            .expect("valid pattern")
    });
    let clean = text
        .replace("\\/", "/")
        .replace("\\u002F", "/")
        .replace("\\u002f", "/")
        .replace("\\u0026", "&")
        .replace("&amp;", "&");
    let (mut media, mut seen_media, mut subtitles, mut seen_subs) = (Vec::new(), HashSet::new(), Vec::new(), HashSet::new());
    for c in MEDIA.captures_iter(&clean) {
        let start = c.get(0).map_or(0, |m| m.start());
        let raw = format!("{}.{}{}", c[1].trim_start_matches(['"', '\'', '(']), &c[2], &c[3]);
        let Ok(url) = page.join(&raw) else { continue };
        let url_str = url.to_string();
        // Storyboard sprites are listed next to real subtitles.
        if url_str.contains("thumbnail") || url_str.contains("storyboard") {
            continue;
        }
        if matches!(c[2].to_ascii_lowercase().as_str(), "vtt" | "srt") {
            if seen_subs.insert(url_str.clone()) {
                subtitles.push((url_str, inline_subtitle_label(&clean, start)));
            }
        } else if seen_media.insert(url_str.clone()) {
            let (label, audio, headers) = inline_stream_context(&clean, start, page);
            media.push(ScannedMedia { url: url_str, label, audio, headers });
        }
    }
    (media, subtitles)
}

/// Media and subtitle addresses mentioned anywhere in a page, including inside scripts.
pub fn scan_media(text: &str, page: &Url) -> (Vec<String>, Vec<String>) {
    let (media, subtitles) = scan_media_details(text, page);
    (media.into_iter().map(|m| m.url).collect(), subtitles.into_iter().map(|(u, _)| u).collect())
}

fn parse_year(s: &str) -> Option<i32> {
    regex(r"\b((?:19|20)\d{2})\b")?.captures(s)?[1].parse().ok()
}

fn first_number(s: &str) -> Option<i32> {
    regex(r"(\d{1,5})")?.captures(s)?[1].parse().ok()
}

/// `(season, episode)` from an address or label such as `season-2/episode-5`, `s2e5`, `ep-5`, `?ep=5`.
pub fn episode_numbers(s: &str) -> (Option<i32>, Option<i32>) {
    let get = |re: &str| regex(re).and_then(|r| r.captures(s).and_then(|c| c[1].parse().ok()));
    (
        get(r"(?i)(?:season|\bs)[-_/ =]?(\d{1,2})(?:\D|$)"),
        get(r"(?i)(?:episode|\bep|\d+e|\be)[-_/ =]?(\d{1,5})(?:\D|$)"),
    )
}

pub fn audio_kind(label: &str) -> Option<AudioKind> {
    let l = label.to_lowercase();
    let has = |w: &[&str]| l.split(|c: char| !c.is_alphanumeric()).any(|x| w.contains(&x));
    if has(&["dub", "dubbed"]) {
        Some(AudioKind::Dub)
    } else if has(&["sub", "subbed", "raw"]) {
        Some(AudioKind::Sub)
    } else {
        None
    }
}

/// Both kinds a label such as "SUB 12 DUB 8" names.
fn audio_kinds(label: &str) -> Vec<AudioKind> {
    let lower = label.to_lowercase();
    let has = |word: &str| lower.split(|c: char| !c.is_alphabetic()).any(|w| w == word || w == format!("{word}bed"));
    [("dub", AudioKind::Dub), ("sub", AudioKind::Sub)].into_iter().filter(|(w, _)| has(w)).map(|(_, a)| a).collect()
}

pub fn quality_label(s: &str) -> Option<String> {
    regex(r"(?i)\b(2160|1440|1080|720|540|480|360)p?\b")?.captures(s).map(|c| format!("{}p", &c[1]))
}

/// Same-site addresses become paths, so ids stay short and survive a change of scheme.
pub fn canonical_id(base: &Url, page: &Url, raw: &str) -> Option<String> {
    let looks_like_address = raw.contains('/') || raw.starts_with('?');
    if !looks_like_address {
        return Some(raw.to_string());
    }
    let mut url = page.join(raw).ok()?;
    url.set_fragment(None);
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if url.host_str() == base.host_str() && url.port_or_known_default() == base.port_or_known_default() {
        Some(url[url::Position::BeforePath..].to_string())
    } else {
        Some(url.to_string())
    }
}

/// Text of the closest heading above a card that is not part of any card.
fn heading_above(card: ElementRef, cards: &HashSet<ego_tree::NodeId>) -> Option<String> {
    let outside = |h: &ElementRef| !cards.contains(&h.id()) && !h.ancestors().any(|a| cards.contains(&a.id()));
    card.ancestors()
        .filter_map(ElementRef::wrap)
        .take(7)
        .take_while(|a| !matches!(a.value().name(), "body" | "html" | "main"))
        .find_map(|a| {
            a.select(&HEADINGS)
                .find(outside)
                .map(|h| squeeze(&h.text().collect::<String>()))
                .filter(|t| !t.is_empty() && t.chars().count() <= 60)
        })
}

struct Extract<'a> {
    bp: &'a Blueprint,
    base: &'a Url,
    page: &'a Url,
}

impl Extract<'_> {
    fn read(rule: &Option<Rule>, node: Node) -> Option<String> {
        rule.as_ref()?.first(node)
    }

    fn all(rule: &Option<Rule>, node: Node) -> Vec<String> {
        rule.as_ref().map(|r| r.values(node)).unwrap_or_default()
    }

    fn image(&self, raw: Option<String>) -> Option<String> {
        self.page.join(raw?.trim()).ok().map(|u| u.to_string())
    }

    fn card(&self, node: Node, wanted: Option<MediaType>) -> Option<Card> {
        let e = &self.bp.extractors;
        let own_link = || Rule::Any(vec!["@href".into(), "a@href".into()]).first(node);
        let raw_id = Self::read(&e.id, node).or_else(own_link)?;
        let id = canonical_id(self.base, self.page, &raw_id)?;
        let fallback = || Rule::Any(vec!["@title".into(), "a@title".into(), "img@alt".into()]).first(node);
        let title = Self::read(&e.title, node).or_else(fallback).map(|t| squeeze(&t)).filter(|t| !t.is_empty())?;
        let media_type = Self::read(&e.card_type, node)
            .and_then(|t| MediaType::parse(&t).or_else(|| MediaType::from_path(&t)))
            .or(wanted)
            .or_else(|| MediaType::from_path(&id))
            .or(self.bp.media_types.first().copied())
            .unwrap_or_default();
        Some(Card {
            id,
            title,
            poster: self.image(Self::read(&e.poster, node)),
            backdrop: self.image(Self::read(&e.card_backdrop, node)),
            year: Self::read(&e.year, node).and_then(|y| parse_year(&y)),
            media_type,
            badge: Self::read(&e.badge, node).map(|b| b.chars().take(16).collect()),
            rating: Self::read(&e.rating, node).map(|r| r.chars().take(8).collect()),
            synopsis: Self::read(&e.card_synopsis, node),
            genres: Self::all(&e.card_genres, node),
            facts: Facts { audio: Self::read(&e.badge, node).map(|b| audio_kinds(&b)).unwrap_or_default(), ..Facts::default() },
            ..Card::default()
        })
    }

    /// Cards in page order, each with the heading it appears under (HTML only).
    fn cards(&self, doc: &Document, wanted: Option<MediaType>) -> Vec<(Option<String>, Card)> {
        let Some(rule) = &self.bp.extractors.cards else { return Vec::new() };
        let nodes = rule.nodes(doc.root());
        let ids: HashSet<_> =
            nodes.iter().filter_map(|n| if let Node::Html(e) = n { Some(e.id()) } else { None }).collect();
        let mut out = Vec::new();
        for node in nodes {
            let Some(card) = self.card(node, wanted) else { continue };
            let heading = if let Node::Html(e) = node { heading_above(e, &ids) } else { None };
            out.push((heading, card));
        }
        out
    }

    fn page_cards(&self, doc: &Document, wanted: Option<MediaType>) -> Vec<Card> {
        let mut seen = HashSet::new();
        self.cards(doc, wanted)
            .into_iter()
            .map(|(_, c)| c)
            .filter(|c| seen.insert(c.id.clone()))
            .take(MAX_CARDS)
            .collect()
    }

    fn episode(&self, node: Node, position: usize) -> Option<(i32, Episode)> {
        let e = &self.bp.extractors;
        let link = || Rule::Any(vec!["@href".into(), "a@href".into()]).first(node);
        let raw = Self::read(&e.episode_id, node).or_else(link)?;
        let id = canonical_id(self.base, self.page, &raw)?;
        let label = match node {
            Node::Html(el) => squeeze(&el.text().collect::<Vec<_>>().join(" ")),
            Node::Json(_) => String::new(),
        };
        let (url_season, url_episode) = episode_numbers(&id);
        let (text_season, text_episode) = episode_numbers(&label);
        let number = Self::read(&e.episode_number, node)
            .and_then(|n| episode_numbers(&n).1.or_else(|| first_number(&n)))
            .or(url_episode)
            .or(text_episode)
            .or_else(|| label.trim().parse().ok())
            .unwrap_or(position as i32 + 1);
        let season = Self::read(&e.episode_season, node).and_then(|s| first_number(&s)).or(url_season).or(text_season);
        let title = Self::read(&e.episode_title, node)
            .map(|t| squeeze(&t))
            // "Episode 5" or "5" repeats the number.
            .filter(|t| regex(r"(?i)^(?:episode|ep\.?)?\s*\d+$").is_none_or(|re| !re.is_match(t)));
        let thumbnail = self.image(Self::read(&e.episode_thumbnail, node));
        Some((season.unwrap_or(1), Episode { id, number, title, thumbnail }))
    }

    /// Without an `episodes` rule, links that look like episodes of this very title count as such.
    fn guess_episodes(&self, doc: &Document) -> Option<Rule> {
        let Document::Html(html) = doc else { return None };
        let (rule, _) = super::inspect::episode_rule(html, self.page)?;
        let slug = self.page.path().trim_end_matches('/').rsplit('/').next().filter(|s| s.len() > 1)?;
        let links = rule.nodes(doc.root());
        let own = links.iter().filter(|n| Rule::from("@href").first(**n).is_some_and(|h| h.contains(slug))).count();
        (own * 2 > links.len()).then_some(rule)
    }

    fn seasons(&self, doc: &Document) -> Vec<Season> {
        let e = &self.bp.extractors;
        let guessed;
        let rule = match &e.episodes {
            Some(r) => r,
            None => match self.guess_episodes(doc) {
                Some(r) => {
                    guessed = r;
                    &guessed
                }
                None => return Vec::new(),
            },
        };
        let mut found: Vec<(i32, Episode)> = Vec::new();
        match &e.seasons {
            Some(containers) => {
                for (i, s) in containers.nodes(doc.root()).into_iter().enumerate() {
                    let number = Self::read(&e.season_number, s).and_then(|n| first_number(&n)).unwrap_or(i as i32 + 1);
                    let episodes = rule.nodes(s).into_iter().enumerate();
                    found.extend(episodes.filter_map(|(j, n)| self.episode(n, j)).map(|(_, ep)| (number, ep)));
                }
            }
            None => {
                let nodes = rule.nodes(doc.root());
                if !nodes.is_empty() {
                    found.extend(nodes.into_iter().enumerate().filter_map(|(j, n)| self.episode(n, j)));
                } else {
                    for (j, raw) in rule.values(doc.root()).into_iter().enumerate() {
                        let Some(id) = canonical_id(self.base, self.page, &raw) else { continue };
                        let (s, ep) = episode_numbers(&id);
                        let number = ep.or_else(|| first_number(&id)).unwrap_or(j as i32 + 1);
                        found.push((s.unwrap_or(1), Episode { id, number, title: None, thumbnail: None }));
                    }
                }
            }
        }
        group_seasons(found)
    }

    fn details(&self, doc: &Document, id: &str) -> MediaDetails {
        let e = &self.bp.extractors;
        let root = doc.root();
        let meta = |selectors: &[&str]| {
            matches!(doc, Document::Html(_))
                .then(|| Rule::Any(selectors.iter().map(|s| Rule::from(*s)).collect()).first(root))
                .flatten()
        };
        let title = Self::read(&e.detail_title, root)
            .or_else(|| meta(&["h1", r#"meta[property="og:title"]@content"#, "title"]))
            .map(|t| squeeze(&t))
            .unwrap_or_default();
        let synopsis = Self::read(&e.synopsis, root)
            .or_else(|| meta(&[r#"meta[property="og:description"]@content"#, r#"meta[name="description"]@content"#]));
        let poster = Self::read(&e.detail_poster, root).or_else(|| meta(&[r#"meta[property="og:image"]@content"#]));
        let seasons = self.seasons(doc);
        let media_type = MediaType::from_path(id)
            .filter(|t| self.bp.media_types.is_empty() || self.bp.media_types.contains(t))
            .unwrap_or_else(|| {
                let fallback = self.bp.media_types.iter().copied();
                if seasons.is_empty() {
                    fallback.min().unwrap_or_default()
                } else {
                    fallback.filter(|t| *t != MediaType::Movie).min().unwrap_or(MediaType::Tv)
                }
            });
        let related = match doc {
            Document::Html(_) => self.page_cards(doc, None).into_iter().filter(|c| c.id != id).take(12).collect(),
            Document::Json(_) => Vec::new(),
        };
        let (mut facts, year) = facts::read(doc);
        let count = seasons.iter().filter(|s| s.number > 0).map(|s| s.episodes.len() as u32).sum::<u32>();
        // What can be watched beats what is announced.
        facts.episodes = Some(count).filter(|n| *n > 0).or(facts.episodes);
        MediaDetails {
            card: Card {
                id: id.to_string(),
                title,
                poster: self.image(poster),
                backdrop: self.image(Self::read(&e.backdrop, root)),
                year: Self::read(&e.detail_year, root).and_then(|y| parse_year(&y)).or(year),
                media_type,
                facts,
                rating: Self::read(&e.detail_rating, root).map(|r| r.chars().take(8).collect()),
                synopsis: synopsis.map(|s| squeeze(&s)),
                genres: dedup(Self::all(&e.genres, root), 8),
                ..Card::default()
            },
            cast: dedup(Self::all(&e.cast, root), 12),
            seasons,
            related,
        }
    }
}

fn dedup(list: Vec<String>, max: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    list.into_iter().filter(|x| seen.insert(x.to_lowercase())).take(max).collect()
}

/// Groups `(season, episode)` pairs, in order and without duplicates.
pub fn group_seasons(found: Vec<(i32, Episode)>) -> Vec<Season> {
    let mut map: std::collections::BTreeMap<i32, Vec<Episode>> = std::collections::BTreeMap::new();
    let mut seen = HashSet::new();
    for (season, ep) in found {
        if seen.insert((season, ep.id.clone())) {
            map.entry(season).or_default().push(ep);
        }
    }
    map.into_iter()
        .map(|(number, mut episodes)| {
            episodes.sort_by_key(|e| e.number);
            Season { number, title: if number == 0 { "Specials".into() } else { format!("Season {number}") }, episodes }
        })
        .collect()
}

/// Everything one watch page tells about streams, extracted before the next request is made.
#[derive(Default)]
struct Finds {
    streams: Vec<ResolvedStream>,
    subtitles: Vec<SubtitleTrack>,
    embeds: Vec<String>,
}

fn host_label(url: &str) -> String {
    let host = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    host.trim_start_matches("www.").to_string()
}

pub fn subtitle_track(url: &str, label: Option<String>) -> SubtitleTrack {
    let file = url.split(['?', '#']).next().unwrap_or(url).rsplit('/').next().unwrap_or_default();
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let label = label.unwrap_or_else(|| {
        let shown: String = percent_encoding::percent_decode_str(stem).decode_utf8_lossy().chars().take(24).collect();
        if shown.is_empty() { "Subtitles".into() } else { shown }
    });
    SubtitleTrack { language: language_code(&label), label, location: Location::Url(url.to_string()) }
}

/// Two-letter code for common names and three-letter codes.
pub fn language_code(label: &str) -> Option<String> {
    const LANGS: &[(&str, &[&str])] = &[
        ("en", &["en", "eng", "english"]), ("es", &["es", "spa", "spanish", "español"]), ("fr", &["fr", "fre", "fra", "french"]),
        ("de", &["de", "ger", "deu", "german"]), ("it", &["it", "ita", "italian"]), ("pt", &["pt", "por", "portuguese"]),
        ("ja", &["ja", "jpn", "japanese"]), ("ko", &["ko", "kor", "korean"]), ("zh", &["zh", "chi", "zho", "chinese"]),
        ("ru", &["ru", "rus", "russian"]), ("ar", &["ar", "ara", "arabic"]), ("hi", &["hi", "hin", "hindi"]),
        ("nl", &["nl", "dut", "nld", "dutch"]), ("pl", &["pl", "pol", "polish"]), ("tr", &["tr", "tur", "turkish"]),
        ("vi", &["vi", "vie", "vietnamese"]), ("id", &["id", "ind", "indonesian"]), ("sv", &["sv", "swe", "swedish"]),
    ];
    let lower = label.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphabetic()).collect();
    LANGS.iter().find(|(_, names)| names.iter().any(|n| words.contains(n))).map(|(code, _)| (*code).to_string())
}

impl SiteProvider {
    pub fn new(fetcher: Fetcher, bp: Blueprint) -> Result<Self> {
        let base = bp.base()?;
        Ok(Self { fetcher, bp, base })
    }

    async fn load(&self, url: &Url, kind: DocKind) -> Result<Page> {
        match kind {
            DocKind::Rendered => {
                let ua = self.user_agent();
                let (body, url) = self.fetcher.app.sniffer.render(&self.fetcher.app, url, ua, self.bp.allow_private_network).await?;
                Ok(Page { url, content_type: "text/html".into(), body })
            }
            DocKind::Sveltekit => {
                let mut page = self.fetcher.get(&sveltekit_url(url), None).await?;
                // Links in the data are relative to the page, not to its data file.
                page.url = url.clone();
                Ok(page)
            }
            _ => self.fetcher.get(url, None).await,
        }
    }

    fn user_agent(&self) -> Option<&str> {
        self.bp.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("user-agent")).map(|(_, v)| v.as_str())
    }

    fn extract<'a>(&'a self, page: &'a Url) -> Extract<'a> {
        Extract { bp: &self.bp, base: &self.base, page }
    }

    async fn list(&self, url: &Url, wanted: Option<MediaType>) -> Result<Vec<Card>> {
        let page = self.load(url, self.bp.document).await?;
        let doc = Document::read(self.bp.document, &page.body)?;
        Ok(self.extract(&page.url).page_cards(&doc, wanted))
    }

    /// Without `{page}` in the template there is only one page.
    fn catalog_page(items: Vec<Card>, page: u32, paged: bool) -> CatalogPage {
        if paged {
            CatalogPage { has_more: items.len() >= 10, items, page, genres: Vec::new() }
        } else {
            super::paginate(items, page)
        }
    }

    fn finds(&self, page: &Page, first: bool) -> Finds {
        let e = &self.bp.extractors;
        let mut finds = Finds::default();
        let referer = vec![("referer".to_string(), page.url.to_string())];
        let make = |url: &str, label: Option<String>, audio: Option<String>, headers: Option<Vec<(String, String)>>, parsed_audio: Option<AudioKind>| {
            let label = label.filter(|l| !l.is_empty()).unwrap_or_else(|| host_label(url));
            kind_from_url(url).map(|kind| ResolvedStream {
                quality: quality_label(&label).or_else(|| quality_label(url)),
                audio: parsed_audio.or_else(|| audio.as_deref().and_then(audio_kind)).or_else(|| audio_kind(&label)),
                label,
                kind,
                location: Location::Url(url.to_string()),
                headers: headers.unwrap_or_else(|| referer.clone()),
                subtitles: Vec::new(),
            })
        };
        let trimmed = page.body.trim_start();
        let kind = if trimmed.starts_with(['{', '[']) { DocKind::Json } else { DocKind::Html };
        if let Ok(doc) = Document::read(kind, &page.body) {
            // Rules describe the site's own watch page, not the third-party player inside it.
            if first {
                let scopes = match &e.streams {
                    Some(r) => r.nodes(doc.root()),
                    None => vec![doc.root()],
                };
                for scope in scopes {
                    let label = e.stream_label.as_ref().and_then(|r| r.first(scope));
                    let audio = e.stream_audio.as_ref().and_then(|r| r.first(scope));
                    for raw in e.embed_or_stream_url.as_ref().map(|r| r.values(scope)).unwrap_or_default() {
                        let Ok(url) = page.url.join(&raw) else { continue };
                        match make(url.as_str(), label.clone(), audio.clone(), None, None) {
                            Some(s) => finds.streams.push(s),
                            None => finds.embeds.push(url.to_string()),
                        }
                    }
                }
                let labels = e.subtitle_label.as_ref().map(|r| r.values(doc.root())).unwrap_or_default();
                for (i, raw) in e.subtitle_url.as_ref().map(|r| r.values(doc.root())).unwrap_or_default().iter().enumerate() {
                    if let Ok(url) = page.url.join(raw) {
                        finds.subtitles.push(subtitle_track(url.as_str(), labels.get(i).cloned()));
                    }
                }
            }
            if let Document::Html(html) = &doc {
                self.html_finds(html, page, &mut finds);
            }
        }
        let (media, subtitles) = scan_media_details(&page.body, &page.url);
        for item in media {
            if !finds.streams.iter().any(|s| s.location == Location::Url(item.url.clone())) {
                finds.streams.extend(make(&item.url, item.label, None, Some(item.headers), item.audio));
            }
        }
        for (url, label) in subtitles {
            if !finds.subtitles.iter().any(|s| s.location == Location::Url(url.clone())) {
                finds.subtitles.push(subtitle_track(&url, label));
            }
        }
        finds
    }

    fn html_finds(&self, html: &Html, page: &Page, finds: &mut Finds) {
        static TRACKS: LazyLock<Selector> = LazyLock::new(|| selector("track[src]"));
        static FRAMES: LazyLock<Selector> = LazyLock::new(|| selector("iframe"));
        for t in html.select(&TRACKS) {
            if let Some(url) = t.value().attr("src").and_then(|s| page.url.join(s).ok()) {
                let label = t.value().attr("label").or(t.value().attr("srclang")).map(str::to_string);
                finds.subtitles.push(subtitle_track(url.as_str(), label));
            }
        }
        for f in html.select(&FRAMES) {
            let src = ["src", "data-src", "data-lazy-src"].iter().find_map(|a| f.value().attr(a));
            if let Some(url) = src.filter(|s| !s.starts_with("about:")).and_then(|s| page.url.join(s).ok()) {
                if !finds.embeds.contains(&url.to_string()) {
                    finds.embeds.push(url.to_string());
                }
            }
        }
    }

    /// Follows the watch page into the players it embeds, level by level. A few are opened at the same time, so a slow
    /// one does not hold up the others.
    async fn crawl(&self, start: &Url) -> Result<(Vec<ResolvedStream>, Vec<SubtitleTrack>)> {
        let first = self.fetcher.get(start, None).await?;
        let limit = Instant::now() + CRAWL_LIMIT;
        let mut seen: HashSet<String> = HashSet::from([start.to_string(), first.url.to_string()]);
        let (mut streams, mut subtitles) = (Vec::new(), Vec::new());
        let (mut pages, mut watch_page, mut hops) = (vec![first], true, 1);
        while !pages.is_empty() {
            let mut next: Vec<(String, Url)> = Vec::new();
            for page in std::mem::take(&mut pages) {
                let finds = self.finds(&page, watch_page);
                watch_page = false;
                streams.extend(finds.streams);
                subtitles.extend(finds.subtitles);
                for address in finds.embeds {
                    if hops < MAX_HOPS && seen.insert(address.clone()) {
                        hops += 1;
                        next.push((address, page.url.clone()));
                    }
                }
            }
            for few in next.chunks(AT_ONCE) {
                let visits = few.iter().map(|(address, referer)| timeout_at(limit, self.visit(address, referer)));
                for ((address, referer), found) in few.iter().zip(join_all(visits).await) {
                    match found.unwrap_or_else(|_| Err(AppError::Upstream("no answer in time".into()))) {
                        Ok(Found::Video(kind)) => streams.push(ResolvedStream {
                            label: host_label(address),
                            kind,
                            location: Location::Url(address.clone()),
                            headers: vec![("referer".into(), referer.to_string())],
                            quality: None,
                            audio: None,
                            subtitles: Vec::new(),
                        }),
                        Ok(Found::Page(page)) => pages.push(page),
                        Err(e) => debug!("embedded player skipped: {e}"),
                    }
                }
            }
        }
        Ok((streams, subtitles))
    }

    async fn visit(&self, address: &str, referer: &Url) -> Result<Found> {
        let url = crate::net::parse_url(address, self.bp.allow_private_network)?;
        self.fetcher.open(&url, Some(referer)).await
    }

    /// Whether a watch page gives its stream away without a browser. Used by the inspector.
    pub async fn has_direct_stream(&self, page: &Url) -> bool {
        self.crawl(page).await.is_ok_and(|(streams, _)| !streams.is_empty())
    }

    fn watch_url(&self, item: &str, episode: Option<&str>) -> Result<Url> {
        match &self.bp.endpoints.stream_url_template {
            Some(t) => {
                let (season, number) = episode
                    .map(|ep| {
                        let (s, n) = episode_numbers(ep);
                        (s, n.or_else(|| first_number(ep)))
                    })
                    .unwrap_or_default();
                let text = |n: Option<i32>| n.map_or_else(|| "1".to_string(), |n| n.to_string());
                self.bp.resolve(&fill(
                    t,
                    &[
                        ("id", item),
                        ("episode", episode.unwrap_or_default()),
                        ("season_number", &text(season)),
                        ("episode_number", &text(number)),
                    ],
                ))
            }
            // Without a template, an episode id is the address of its watch page.
            None => match episode.filter(|e| !e.is_empty()) {
                Some(e) => self.bp.resolve(e),
                None => self.bp.detail_url(item),
            },
        }
    }
}

#[async_trait]
impl MediaProvider for SiteProvider {
    async fn home(&self) -> Result<HomeFeed> {
        // Without a home address, the base address itself is meant, including a path such as `/home`.
        let page = self.load(&self.bp.resolve(&self.bp.endpoints.home)?, self.bp.document).await?;
        let doc = Document::read(self.bp.document, &page.body)?;
        let mut shelves: Vec<Shelf> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for (heading, card) in self.extract(&page.url).cards(&doc, None) {
            let title = heading.unwrap_or_else(|| self.bp.display_name.clone());
            let i = *at.entry(title.clone()).or_insert_with(|| {
                shelves.push(Shelf { title, items: Vec::new() });
                shelves.len() - 1
            });
            let items = &mut shelves[i].items;
            if items.len() < 40 && !items.iter().any(|c| c.id == card.id) {
                items.push(card);
            }
        }
        // A single card under its own heading is a banner; fold it into the first real shelf.
        let (mut real, small): (Vec<_>, Vec<_>) = shelves.into_iter().partition(|s| s.items.len() >= 3);
        let loose: Vec<Card> = small.into_iter().flat_map(|s| s.items).collect();
        if real.is_empty() && !loose.is_empty() {
            real.push(Shelf { title: self.bp.display_name.clone(), items: loose });
        }
        real.truncate(12);
        Ok(HomeFeed { shelves: real })
    }

    async fn catalog(&self, media_type: MediaType, page: u32) -> Result<CatalogPage> {
        if let Some(url) = self.bp.catalog_url(media_type, page) {
            let paged = match &self.bp.endpoints.catalog_url_template {
                Some(CatalogTemplate::One(t)) => Blueprint::pages(t),
                Some(CatalogTemplate::PerType(m)) => m.get(&media_type).is_some_and(|t| Blueprint::pages(t)),
                None => false,
            };
            return Ok(Self::catalog_page(self.list(&url?, Some(media_type)).await?, page, paged));
        }
        // No list page for this type: use what the home page shows of it.
        let mut seen = HashSet::new();
        let items = self.home().await?.shelves.into_iter().flat_map(|s| s.items);
        let items = items.filter(|c| c.media_type == media_type && seen.insert(c.id.clone())).collect();
        Ok(super::paginate(items, page))
    }

    async fn search(&self, query: &str, page: u32) -> Result<CatalogPage> {
        let Some(t) = &self.bp.endpoints.search_url_template else {
            return Err(AppError::Unsupported("This connection has no search address".into()));
        };
        let url = self.bp.resolve(&fill(t, &[("query", query), ("page", &page.to_string())]))?;
        Ok(Self::catalog_page(self.list(&url, None).await?, page, Blueprint::pages(t)))
    }

    async fn details(&self, item_id: &str) -> Result<MediaDetails> {
        let kind = self.bp.detail_kind();
        let page = self.load(&self.bp.detail_url(item_id)?, kind).await?;
        let mut details = {
            let doc = Document::read(kind, &page.body)?;
            self.extract(&page.url).details(&doc, item_id)
        };
        if let Some(t) = &self.bp.endpoints.episodes_url_template {
            let page = self.load(&self.bp.resolve(&fill(t, &[("id", item_id)]))?, kind).await?;
            let doc = Document::read(kind, &page.body)?;
            details.seasons = self.extract(&page.url).seasons(&doc);
        }
        if details.card.title.is_empty() {
            return Err(AppError::Upstream("The title page could not be read. Check detail_title in the blueprint.".into()));
        }
        Ok(details)
    }

    async fn resolve_streams(&self, item_id: &str, episode_id: Option<&str>) -> Result<Vec<ResolvedStream>> {
        let url = self.watch_url(item_id, episode_id)?;
        let (mut streams, mut subtitles) = (Vec::new(), Vec::new());
        let mut problem = None;
        if self.bp.stream_resolver != Resolver::HeadlessSniff {
            match self.crawl(&url).await {
                Ok(found) => (streams, subtitles) = found,
                Err(e) => problem = Some(e),
            }
        }
        if streams.is_empty() && self.bp.stream_resolver != Resolver::JsonApi && self.fetcher.app.tools().browser.is_some() {
            let sniffed = self
                .fetcher
                .app
                .sniffer
                .sniff(&self.fetcher.app, &url, self.user_agent(), self.bp.allow_private_network)
                .await?;
            streams = sniffed.streams;
            subtitles.extend(sniffed.subtitles);
        }
        if streams.is_empty() {
            return Err(problem.unwrap_or_else(|| {
                AppError::Upstream(if self.fetcher.app.tools().browser.is_none() {
                    crate::sniffer::no_browser("No stream was found in the page.")
                } else {
                    "No playable stream was found on this page".into()
                })
            }));
        }
        let mut seen = HashSet::new();
        streams.retain(|s| seen.insert(format!("{:?}", s.location)));
        let mut seen = HashSet::new();
        subtitles.retain(|s| seen.insert(format!("{:?}", s.location)));
        for s in &mut streams {
            if s.subtitles.is_empty() {
                s.subtitles.clone_from(&subtitles);
            }
        }
        // HLS first: it adapts to the iPad and seeks best.
        streams.sort_by_key(|s| match s.kind {
            StreamKind::Hls => 0,
            StreamKind::File => 1,
            StreamKind::Dash => 2,
        });
        streams.truncate(24);
        Ok(streams)
    }

    fn needs_browser(&self) -> bool {
        self.bp.detail_kind() == DocKind::Rendered
    }

    fn media_types(&self) -> Vec<MediaType> {
        if self.bp.media_types.is_empty() { vec![MediaType::Movie, MediaType::Tv] } else { self.bp.media_types.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn blueprint(v: serde_json::Value) -> Blueprint {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn html_home_cards_and_headings() {
        let bp = blueprint(json!({
            "base_url": "https://a.test", "media_types": ["movie", "tv"],
            "extractors": {"cards": ".card", "title": "h3", "poster": "img@src", "id": "a@href", "year": {"rule": "@text", "regex": "((?:19|20)\\d{2})"}}
        }));
        let html = r#"<body><section><h2>Trending now</h2><div class="row">
            <div class="card"><a href="/movie/one#x"><img src="//img.test/1.webp"></a><h3>One</h3><i>2001</i></div>
            <div class="card"><a href="https://a.test/tv/two"><img src="p/2.jpg"></a><h3>Two</h3></div></div></section>
            <section><h2>New</h2><div class="card"><a href="https://b.test/x"></a><h3>Three</h3></div>
            <div class="card"><h3>No link</h3></div></section></body>"#;
        let (base, page) = (Url::parse("https://a.test").unwrap(), Url::parse("https://a.test/home/").unwrap());
        let doc = Document::read(DocKind::Html, html).unwrap();
        let got = Extract { bp: &bp, base: &base, page: &page }.cards(&doc, None);
        let brief: Vec<_> = got.iter().map(|(h, c)| (h.as_deref().unwrap(), c.id.as_str(), c.title.as_str())).collect();
        assert_eq!(
            brief,
            [("Trending now", "/movie/one", "One"), ("Trending now", "/tv/two", "Two"), ("New", "https://b.test/x", "Three")]
        );
        assert_eq!(got[0].1.poster.as_deref(), Some("https://img.test/1.webp"));
        assert_eq!((got[0].1.year, got[0].1.media_type), (Some(2001), MediaType::Movie));
        assert_eq!((got[1].1.year, got[1].1.media_type), (None, MediaType::Tv));
    }

    #[test]
    fn html_details_with_episodes() {
        let bp = blueprint(json!({
            "base_url": "https://a.test", "media_types": ["movie", "tv"],
            "extractors": {"genres": ".g a", "episodes": ".eps a", "episode_title": "span"}
        }));
        let html = r#"<head><meta property="og:description" content="About  it"><meta property="og:image" content="/b.jpg"></head>
            <h1>Show</h1><p class="g"><a>Drama</a><a>drama</a><a>War</a></p>
            <div class="eps"><a href="/show/season-1/episode-2"><span>Second</span></a><a href="/show/season-1/episode-1"><span>Episode 1</span></a>
            <a href="/show/season-2/episode-1">1</a></div>"#;
        let url = Url::parse("https://a.test/show").unwrap();
        let doc = Document::read(DocKind::Html, html).unwrap();
        let d = Extract { bp: &bp, base: &url, page: &url }.details(&doc, "/show");
        assert_eq!((d.card.title.as_str(), d.card.synopsis.as_deref()), ("Show", Some("About it")));
        assert_eq!(d.card.poster.as_deref(), Some("https://a.test/b.jpg"));
        assert_eq!(d.card.genres, ["Drama", "War"]);
        assert_eq!(d.card.media_type, MediaType::Tv);
        assert_eq!(d.seasons.len(), 2);
        let eps: Vec<_> = d.seasons[0].episodes.iter().map(|e| (e.number, e.title.as_deref())).collect();
        assert_eq!(eps, [(1, None), (2, Some("Second"))]);
    }

    #[test]
    fn episodes_without_a_rule_must_belong_to_the_title() {
        let bp = blueprint(json!({"base_url": "https://a.test"}));
        let url = Url::parse("https://a.test/show/abc").unwrap();
        let count = |html: &str| {
            let doc = Document::read(DocKind::Html, html).unwrap();
            Extract { bp: &bp, base: &url, page: &url }.seasons(&doc).iter().map(|s| s.episodes.len()).sum::<usize>()
        };
        assert_eq!(count(r#"<a href="/show/abc/episode-1">1</a><a href="/show/abc/episode-2">2</a>"#), 2);
        assert_eq!(count(r#"<h3>Latest</h3><a href="/show/xyz/episode-9">Xyz 9</a>"#), 0);
    }

    #[test]
    fn json_cards_and_nested_seasons() {
        let bp = blueprint(json!({
            "base_url": "https://a.test", "document": "json",
            "extractors": {
                "cards": "json:results[*]", "id": "json:slug", "title": "json:name", "year": "json:released",
                "poster": {"rule": "json:poster_path", "template": "https://img.test/w500{value}"},
                "card_type": "json:type", "card_genres": "json:genres[*].name",
                "detail_title": "json:name", "seasons": "json:seasons[*]", "season_number": "json:season",
                "episodes": "json:episodes[*]", "episode_id": "json:id", "episode_number": "json:n", "episode_title": "json:t"
            }
        }));
        let url = Url::parse("https://a.test/").unwrap();
        let x = Extract { bp: &bp, base: &url, page: &url };
        let list = Document::Json(json!({"results": [{"slug": "one", "name": "One", "released": "1999-01-01", "poster_path": "/p.jpg",
            "type": "series", "genres": [{"name": "Drama"}]}, {"slug": "no-title"}]}));
        let cards = x.page_cards(&list, None);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].poster.as_deref(), Some("https://img.test/w500/p.jpg"));
        assert_eq!((cards[0].year, cards[0].media_type, cards[0].genres.as_slice()), (Some(1999), MediaType::Tv, ["Drama".to_string()].as_slice()));

        let title = Document::Json(json!({"name": "One", "seasons": [{"season": 2, "episodes": [{"id": "e9", "n": 1, "t": "Pilot"}]}]}));
        let d = x.details(&title, "one");
        assert_eq!((d.seasons[0].number, d.seasons[0].episodes[0].id.as_str()), (2, "e9"));
        assert_eq!(d.seasons[0].episodes[0].title.as_deref(), Some("Pilot"));
    }

    #[test]
    fn media_in_scripts() {
        let page = Url::parse("https://a.test/watch/1").unwrap();
        let (media, subs) = scan_media(
            r#"<script>player({file:"https:\/\/cdn.test\/v\/master.m3u8?t=1\u0026e=2", tracks:[{file:"/subs/en.vtt"},{file:"//x.test/thumbnails.vtt"}]});
            var m = '//cdn.test/a.mp4'; go("/local/b.m3u8")</script><a href="https://a.test/page.html">"#,
            &page,
        );
        assert_eq!(media, ["https://cdn.test/v/master.m3u8?t=1&e=2", "https://cdn.test/a.mp4", "https://a.test/local/b.m3u8"]);
        assert_eq!(subs, ["https://a.test/subs/en.vtt"]);
    }

    #[test]
    fn numbers_labels_and_languages() {
        assert_eq!(episode_numbers("/show/season-2/episode-15"), (Some(2), Some(15)));
        assert_eq!(episode_numbers("/x-s1e03-title"), (Some(1), Some(3)));
        assert_eq!(episode_numbers("/anime/name-ep-7"), (None, Some(7)));
        assert_eq!(episode_numbers("/watch?ep=1071"), (None, Some(1071)));
        assert_eq!(audio_kind("Server 1 (Dub)"), Some(AudioKind::Dub));
        assert_eq!(audio_kind("Subtitles"), None);
        assert_eq!(quality_label("Mirror 1080p"), Some("1080p".into()));
        assert_eq!(language_code("English [CC]"), Some("en".into()));
        assert_eq!(subtitle_track("https://a.test/s/French.srt?x", None).language.as_deref(), Some("fr"));
    }

    #[test]
    fn inline_headers_subtitle_labels_and_regex_episodes() {
        let page_url = Url::parse("https://a.test/watch/show/x").unwrap();
        let body = r#"<script>
            var d = {episodes:[{id:"1",number:1},{id:"2",number:2}],
            tracks:[{track:"dub",servers:[{server:"srv-1",headers:{Origin:"https://embed.test",Referer:"https://embed.test/"},streams:[{url:"https://cdn.test/s/1.m3u8"}]}]}]};
            var sub = {language:"en",label:"English",file:"https://sub.test/hash123.vtt",format:"vtt"};
        </script>"#;
        let bp = blueprint(json!({
            "base_url": "https://a.test",
            "extractors": {"episodes": {"rule": "regex:(?:[,{;]|\\.)number[:=](\\d+)", "template": "?ep={value}"}}
        }));
        let doc = Document::read(DocKind::Html, body).unwrap();
        let x = Extract { bp: &bp, base: &Url::parse("https://a.test").unwrap(), page: &page_url };
        let seasons = x.seasons(&doc);
        assert_eq!(seasons.len(), 1);
        assert_eq!(seasons[0].episodes.len(), 2);
        assert_eq!(seasons[0].episodes[1].id, "/watch/show/x?ep=2");

        let (media, subs) = scan_media_details(body, &page_url);
        assert_eq!(media.len(), 1);
        assert_eq!(media[0].label.as_deref(), Some("srv-1"));
        assert_eq!(media[0].audio, Some(AudioKind::Dub));
        assert_eq!(
            media[0].headers,
            vec![
                ("origin".to_string(), "https://embed.test".to_string()),
                ("referer".to_string(), "https://embed.test/".to_string()),
            ]
        );
        assert_eq!(subs, vec![("https://sub.test/hash123.vtt".to_string(), Some("English".to_string()))]);
    }
}
