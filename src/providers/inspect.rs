//! "Inspect & Build API": looks at an address and drafts a connection for it.
//!
//! Everything here is heuristics over structure (repeating cards, forms, embedded data). There are no
//! site-specific rules, and the result is a draft the user can edit and test.

use super::{
    Card, Fetcher, MediaProvider, MediaType, Page,
    blueprint::{Blueprint, CatalogTemplate, Endpoints, Extractors, Resolver},
    documents::{DocKind, Document, selector, sveltekit_url},
    m3u,
    rules::{Node, Rule, json_path, regex, squeeze},
    site::{SiteProvider, canonical_id, scan_media},
};
use crate::error::{AppError, Result};
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::LazyLock,
};
use url::Url;

#[derive(Debug, Serialize)]
pub struct Report {
    /// `site`, `stremio` or `m3u`.
    pub kind: &'static str,
    pub name: String,
    pub base_url: String,
    pub blueprint: Value,
    /// What was found and what the user should check, in plain words.
    pub notes: Vec<String>,
    pub preview: Vec<Card>,
}

static LINKS: LazyLock<Selector> = LazyLock::new(|| selector("a[href]"));
static IMAGES: LazyLock<Selector> = LazyLock::new(|| selector("img"));

fn is_class_name(c: &str) -> bool {
    regex(r"^[A-Za-z_][A-Za-z0-9_-]*$").is_some_and(|re| re.is_match(c))
}

/// Links worth following from a card: a page of its own on some web server.
fn usable(href: &str) -> bool {
    let h = href.trim();
    !h.is_empty() && !h.starts_with('#') && h != "/" && !["javascript:", "mailto:", "tel:", "data:"].iter().any(|p| h.to_lowercase().starts_with(p))
}

fn hrefs<'a>(el: ElementRef<'a>) -> HashSet<&'a str> {
    let own = el.value().attr("href").filter(|_| el.value().name() == "a");
    own.into_iter().chain(el.select(&LINKS).filter_map(|a| a.value().attr("href"))).filter(|h| usable(h)).collect()
}

/// The largest element around a picture that still links to a single page: one card.
fn card_around(img: ElementRef) -> Option<(ElementRef, String)> {
    let mut best: Option<(ElementRef, String)> = None;
    for el in img.ancestors().filter_map(ElementRef::wrap).take(7) {
        if matches!(el.value().name(), "body" | "html" | "main" | "header" | "nav" | "footer") {
            break;
        }
        let links = hrefs(el);
        match links.len() {
            0 => {}
            1 => best = Some((el, links.into_iter().next()?.to_string())),
            _ => break,
        }
    }
    best
}

/// Selectors that cover many cards while matching little else, best first.
fn card_selectors(doc: &Html, cards: &[(ElementRef, String)]) -> Vec<String> {
    let mut votes: HashMap<String, HashSet<&str>> = HashMap::new();
    for (el, href) in cards {
        let tag = el.value().name();
        for c in el.value().classes().filter(|c| is_class_name(c)) {
            votes.entry(format!("{tag}.{c}")).or_default().insert(href);
        }
        let parent = el.parent().and_then(ElementRef::wrap);
        for c in parent.iter().flat_map(|p| p.value().classes()).filter(|c| is_class_name(c)) {
            votes.entry(format!(".{c} > {tag}")).or_default().insert(href);
        }
        // "/movie/some-title" → every link below /movie/
        let path = href.split_once("://").map_or(href.as_str(), |(_, r)| r.split_once('/').map_or("", |(_, p)| p));
        let first = path.trim_start_matches('/').split('/').next().unwrap_or_default();
        if is_class_name(first) && path.trim_matches('/').contains('/') {
            votes.entry(format!("a[href*=\"/{first}/\"]")).or_default().insert(href);
        }
    }
    let score = |sel: &str, count: usize| -> Option<f64> {
        let parsed = Selector::parse(sel).ok()?;
        let (mut total, mut good) = (0, 0);
        for el in doc.select(&parsed) {
            total += 1;
            good += usize::from(hrefs(el).len() == 1 && el.select(&IMAGES).next().is_some());
        }
        let precision = good as f64 / f64::from(total.max(1));
        let telling = regex(r"(?i)card|item|poster|movie|film|show|anime|entry|post|thumb|tile|title").is_some_and(|re| re.is_match(sel));
        (precision >= 0.7).then_some(count as f64 * precision * if telling { 1.15 } else { 1.0 })
    };
    // Equal scores: a class of the card itself beats its container, which beats the bare link, because titles often
    // stand next to the link. `film-card` says more than `item`, which other pages may use for something else.
    let rank = |sel: &str| if sel.starts_with("a[href") { 0 } else if sel.contains('>') { 1 } else { 2 };
    let mut found: Vec<(f64, &String)> = votes
        .iter()
        .filter(|(_, links)| links.len() >= 3)
        .filter_map(|(sel, links)| Some((score(sel, links.len())?, sel)))
        .collect();
    found.sort_by(|a, b| {
        b.0.total_cmp(&a.0).then(rank(b.1).cmp(&rank(a.1))).then(b.1.len().cmp(&a.1.len())).then(a.1.cmp(b.1))
    });
    found.into_iter().take(12).map(|(_, sel)| sel.clone()).collect()
}

/// Tries `candidates` inside every card and returns the first that works for at least `share` of them.
fn best_rule(cards: &[ElementRef], candidates: &[&str], share: f64, good: impl Fn(&str) -> bool) -> Option<Rule> {
    candidates.iter().map(|c| Rule::from(*c)).find(|rule| {
        let values: Vec<String> = cards.iter().filter_map(|c| rule.first(Node::Html(*c))).filter(|v| good(v)).collect();
        let distinct: HashSet<&String> = values.iter().collect();
        values.len() as f64 >= cards.len() as f64 * share && !values.is_empty() && (share < 0.6 || distinct.len() * 2 > values.len())
    })
}

/// Rules for the repeating cards of an HTML page, and how many there are.
fn html_cards(doc: &Html) -> Option<(Extractors, usize)> {
    let found: Vec<(ElementRef, String)> = doc.select(&IMAGES).take(800).filter_map(card_around).collect();
    // A selector is only useful if titles can be read inside it, so go on to the next one otherwise.
    card_selectors(doc, &found).iter().find_map(|sel| card_rules(doc, sel))
}

fn card_rules(doc: &Html, sel: &str) -> Option<(Extractors, usize)> {
    let parsed = Selector::parse(sel).ok()?;
    let cards: Vec<ElementRef> = doc.select(&parsed).collect();
    let is_link = cards.iter().all(|c| c.value().name() == "a");
    let words = |v: &str| (1..=150).contains(&v.chars().count()) && v.chars().any(char::is_alphanumeric) && !v.contains("http");
    let title = best_rule(
        &cards,
        &["[class*=\"title\"]", "[class*=\"name\"]", "h1, h2, h3, h4, h5, h6", "a@title", "@title", "figcaption", "img@alt", "@text"],
        0.7,
        words,
    )?;
    let posters: Vec<Rule> = ["img@data-src", "img@data-lazy-src", "img@data-original", "img@data-srcset", "img@src", "img@srcset"]
        .into_iter()
        .map(Rule::from)
        .filter(|r| cards.iter().any(|c| r.first(Node::Html(*c)).is_some()))
        .collect();
    let year = regex(r"\b(?:19|20)\d{2}\b")?;
    let with_year = cards.iter().filter(|c| year.is_match(&c.text().collect::<Vec<_>>().join(" "))).count();
    let short = |v: &str| v.chars().count() <= 14;
    Some((
        Extractors {
            cards: Some(sel.into()),
            id: Some(if is_link { "@href" } else { "a@href" }.into()),
            title: Some(title),
            poster: Some(if posters.len() == 1 { posters[0].clone() } else { Rule::Any(posters) }),
            year: (with_year * 5 >= cards.len() * 2)
                .then(|| serde_json::from_value(json!({"rule": "@text", "regex": r"\b((?:19|20)\d{2})\b"})).expect("valid rule")),
            badge: best_rule(&cards, &["[class*=\"quality\"]", "[class*=\"badge\"]", "[class*=\"episode\"]", "[class*=\"ep-\"]", "[class*=\"tag\"]"], 0.4, short),
            rating: best_rule(&cards, &["[class*=\"rating\"]", "[class*=\"imdb\"]", "[class*=\"score\"]"], 0.4, |v| {
                short(v) && v.chars().any(|c| c.is_ascii_digit())
            }),
            ..Extractors::default()
        },
        cards.len(),
    ))
}

const TITLE_KEYS: &[&str] = &["title", "name", "original_title", "originalTitle", "title_english", "titleText", "label"];
const ID_KEYS: &[&str] = &["slug", "url", "href", "permalink", "link", "path", "id", "_id", "mal_id", "tmdb_id", "imdb_id", "uuid"];
const POSTER_KEYS: &[&str] = &[
    "poster", "poster_path", "posterUrl", "poster_url", "posterPath", "cover", "coverImage", "coverUrl", "cover_url", "image", "imageUrl",
    "image_url", "img", "thumbnail", "thumb", "picture", "artwork", "images",
];

fn key_in(sample: &[&Value], keys: &[&'static str]) -> Option<&'static str> {
    keys.iter().copied().find(|k| {
        let has = sample.iter().filter(|o| o.get(*k).is_some_and(|v| !v.is_null() && v != "")).count();
        has * 10 >= sample.len() * 7
    })
}

fn path_key(path: &str, key: &str) -> String {
    let plain = regex(r"^[A-Za-z_][A-Za-z0-9_-]*$").is_some_and(|re| re.is_match(key));
    if !plain {
        format!("{path}['{key}']")
    } else if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn card_arrays(v: &Value, path: &str, depth: usize, out: &mut BTreeMap<String, usize>) {
    if depth > 12 {
        return;
    }
    match v {
        Value::Array(a) => {
            let objects: Vec<&Value> = a.iter().filter(|x| x.is_object()).take(20).collect();
            if objects.len() >= 2 && key_in(&objects, TITLE_KEYS).is_some() && key_in(&objects, ID_KEYS).is_some() {
                let weight = if key_in(&objects, POSTER_KEYS).is_some() { 3 } else { 1 };
                *out.entry(format!("{path}[*]")).or_default() += a.len() * weight;
            }
            for x in a.iter().take(30) {
                card_arrays(x, &format!("{path}[*]"), depth + 1, out);
            }
        }
        Value::Object(o) => o.iter().for_each(|(k, x)| card_arrays(x, &path_key(path, k), depth + 1, out)),
        _ => {}
    }
}

/// Rules for the largest list of titled things in a JSON document.
fn json_cards(root: &Value) -> Option<(Extractors, usize, Vec<String>)> {
    let mut found = BTreeMap::new();
    card_arrays(root, "", 0, &mut found);
    let (path, _) = found.into_iter().max_by_key(|(_, n)| *n)?;
    let items = json_path(root, &path);
    let sample: Vec<&Value> = items.iter().copied().take(20).collect();
    let id_key = key_in(&sample, ID_KEYS)?;
    let rule = |k: &str| Rule::Text(format!("json:{k}"));
    let poster = key_in(&sample, POSTER_KEYS).map(|k| {
        let first = sample.iter().find_map(|o| o[k].as_str()).unwrap_or_default();
        // TMDB data stores only the file name of a picture.
        if k.to_lowercase().replace('_', "") == "posterpath" && first.starts_with('/') && first.matches('/').count() == 1 {
            serde_json::from_value(json!({"rule": format!("json:{k}"), "template": "https://image.tmdb.org/t/p/w500{value}"}))
                .expect("valid rule")
        } else if sample.iter().any(|o| o[k].is_object()) {
            // {"images": {"webp": {"large_image_url": ...}}}
            Rule::Any(vec![rule(&format!("{k}..large_image_url")), rule(&format!("{k}..large")), rule(&format!("{k}..url")), rule(k)])
        } else {
            rule(k)
        }
    });
    let optional = |keys: &[&'static str]| key_in(&sample, keys).map(rule);
    let ids: Vec<String> = sample
        .iter()
        .filter_map(|o| o[id_key].as_str().map(str::to_string).or_else(|| o[id_key].as_i64().map(|n| n.to_string())))
        .collect();
    Some((
        Extractors {
            cards: Some(rule(&path)),
            id: Some(rule(id_key)),
            title: key_in(&sample, TITLE_KEYS).map(rule),
            poster,
            year: optional(&["year", "release_year", "releaseYear", "release_date", "releaseDate", "first_air_date", "aired", "date"]),
            badge: optional(&["quality", "episode_count", "episodes_count"]),
            rating: optional(&["rating", "score", "vote_average", "imdb_rating", "averageScore"]),
            card_synopsis: optional(&["synopsis", "overview", "description", "plot"]),
            card_type: optional(&["type", "media_type", "mediaType", "kind", "format"]),
            card_genres: optional(&["genres", "genre", "categories"]),
            ..Extractors::default()
        },
        items.len(),
        ids,
    ))
}

/// `/title/abc-123` + id `abc-123` → `/title/{id}`, learned from any link in the page.
fn detail_template(html: &Html, base: &Url, page: &Url, ids: &[String]) -> Option<String> {
    let links: Vec<String> =
        html.select(&LINKS).filter_map(|a| canonical_id(base, page, a.value().attr("href")?)).filter(|l| l.starts_with('/')).collect();
    ids.iter().filter(|id| !id.contains('/')).find_map(|id| {
        links.iter().find_map(|l| {
            let path = l.split('?').next()?;
            let segment = path.split('/').any(|s| s == id);
            segment.then(|| path.replacen(&format!("/{id}"), "/{id}", 1))
        })
    })
}

fn search_template(html: &Html, base: &Url, page: &Url) -> Option<(String, bool)> {
    static FORMS: LazyLock<Selector> = LazyLock::new(|| selector("form"));
    static INPUTS: LazyLock<Selector> =
        LazyLock::new(|| selector(r#"input[type="search"][name], input[type="text"][name], input:not([type])[name]"#));
    static LD: LazyLock<Selector> = LazyLock::new(|| selector(r#"script[type="application/ld+json"]"#));
    let local = |u: Url| canonical_id(base, page, u.as_str());
    for f in html.select(&FORMS) {
        if f.value().attr("method").is_some_and(|m| m.eq_ignore_ascii_case("post")) {
            continue;
        }
        let Some(name) = f.select(&INPUTS).find_map(|i| i.value().attr("name")) else { continue };
        if ["email", "mail", "user", "login", "pass"].iter().any(|w| name.to_lowercase().contains(w)) {
            continue;
        }
        let action = page.join(f.value().attr("action").unwrap_or("")).ok()?;
        let path = local(action)?;
        let glue = if path.contains('?') { '&' } else { '?' };
        return Some((format!("{path}{glue}{name}={{query}}"), true));
    }
    // schema.org SearchAction: ".../search?q={search_term_string}"
    for s in html.select(&LD) {
        let text: String = s.text().collect();
        if let Some(c) = regex(r#""(?:target|urlTemplate)"\s*:\s*"([^"]+\{[a-z_]+\}[^"]*)""#)?.captures(&text) {
            let url = regex(r"\{[a-z_]+\}")?.replace(&c[1], "{query}").replace("\\/", "/");
            let origin = base.origin().ascii_serialization();
            return Some((url.strip_prefix(&origin).unwrap_or(&url).to_string(), true));
        }
    }
    let link = html.select(&LINKS).find_map(|a| {
        let href = a.value().attr("href")?;
        regex(r"(?i)(?:^|/)search/?(?:\?.*)?$")?.is_match(href).then(|| href.split('?').next().unwrap_or(href).to_string())
    });
    let path = canonical_id(base, page, page.join(&link?).ok()?.as_str())?;
    Some((format!("{path}?q={{query}}"), false))
}

/// List pages per type, from navigation links such as "Movies".
fn catalog_links(html: &Html, base: &Url, page: &Url) -> BTreeMap<MediaType, String> {
    let mut out: BTreeMap<MediaType, String> = BTreeMap::new();
    for a in html.select(&LINKS) {
        let Some(path) = a.value().attr("href").and_then(|h| canonical_id(base, page, h)).filter(|p| p.starts_with('/')) else { continue };
        let last = path.split('?').next().unwrap_or_default().trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_lowercase();
        let text = squeeze(&a.text().collect::<String>()).to_lowercase();
        let kind = match (last.as_str(), text.as_str()) {
            ("movies" | "movie" | "films" | "film", _) | (_, "movies" | "films") => MediaType::Movie,
            ("tv" | "series" | "shows" | "tv-shows" | "tv-series" | "tvshows", _) | (_, "tv shows" | "tv series" | "series" | "shows") => MediaType::Tv,
            ("anime" | "animes" | "anime-list", _) | (_, "anime") => MediaType::Anime,
            _ => continue,
        };
        out.entry(kind).or_insert(path);
    }
    out
}

/// Turns a "page 2" link into a `{page}` template.
fn page_template(html: &Html, base: &Url, page: &Url, path: &str) -> Option<String> {
    let query = regex(r"(?i)([?&](?:page|p|pg|paged)=)2(?:&|$)")?;
    let folder = regex(r"(?i)(/(?:page|p)[/-])2(?:/|$)")?;
    let stem = path.split('?').next()?.trim_end_matches('/');
    html.select(&LINKS).filter_map(|a| canonical_id(base, page, a.value().attr("href")?)).filter(|l| l.starts_with(stem)).find_map(|l| {
        for re in [&query, &folder] {
            if let Some(m) = re.captures(&l).and_then(|c| c.get(1)) {
                return Some(format!("{}{{page}}{}", &l[..m.end()], &l[m.end() + 1..]));
            }
        }
        None
    })
}

/// Which links on a title page are episodes, and how many there are.
pub fn episode_rule(html: &Html, page: &Url) -> Option<(Rule, usize)> {
    let candidates = [
        "a[class*=\"episode\"]", "[class*=\"episode\"] a[href]", "[id*=\"episode\"] a[href]", "a[href*=\"/episode\"]", "a[href*=\"-episode-\"]",
        "a[href*=\"/ep-\"]", "a[href*=\"-ep-\"]", "a[href*=\"ep=\"]", "a[href*=\"/season\"]",
    ];
    candidates.iter().find_map(|c| {
        let sel = Selector::parse(c).ok()?;
        let links: HashSet<&str> = html
            .select(&sel)
            .filter(|a| !a.ancestors().filter_map(ElementRef::wrap).any(|p| matches!(p.value().name(), "nav" | "header" | "footer")))
            .filter_map(|a| a.value().attr("href"))
            .filter(|h| usable(h) && page.join(h).is_ok_and(|u| u.path() != page.path() || u.query() != page.query()))
            .collect();
        (!links.is_empty()).then(|| ((*c).into(), links.len()))
    })
}

struct DetailGuess {
    episodes: Option<(Rule, usize)>,
    extractors: Extractors,
    media: usize,
    frames: usize,
    watch_link: Option<&'static str>,
}

fn read_detail(page: &Page) -> DetailGuess {
    let html = Html::parse_document(&page.body);
    let count = |s: &str| Selector::parse(s).map_or(0, |s| html.select(&s).count());
    let pick = |list: &[&'static str], max: usize| list.iter().find(|s| (1..=max).contains(&count(s))).map(|s| Rule::from(*s));
    DetailGuess {
        episodes: episode_rule(&html, &page.url),
        media: scan_media(&page.body, &page.url).0.len(),
        frames: count("iframe[src], iframe[data-src]"),
        watch_link: ["a[href*=\"/watch\"]@href", "a[class*=\"play\"]@href", "a[class*=\"watch\"]@href"]
            .into_iter()
            .find(|s| Rule::from(*s).first(Node::Html(html.root_element())).is_some_and(|h| usable(&h))),
        extractors: Extractors {
            detail_title: pick(&["h1"], 3),
            synopsis: pick(&["[class*=\"synopsis\"]", "[class*=\"overview\"]", "[class*=\"description\"]", "[class*=\"plot\"]"], 2),
            genres: pick(&["a[href*=\"/genre\"]", "a[href*=\"genre=\"]", "[class*=\"genre\"] a"], 12),
            cast: pick(&["a[href*=\"/actor\"]", "a[href*=\"/cast\"]", "a[href*=\"/person\"]", "[class*=\"cast\"] a"], 40),
            ..Extractors::default()
        },
    }
}

fn site_name(html: &Html, base: &Url) -> String {
    let meta = Rule::from(r#"meta[property="og:site_name"]@content"#).first(Node::Html(html.root_element()));
    let host = base.host_str().unwrap_or_default().trim_start_matches("www.").to_string();
    meta.map(|m| squeeze(&m)).filter(|m| m.chars().count() <= 40).unwrap_or(host)
}

/// Embedded framework data in the page, if it lists titles.
fn embedded_cards(body: &str, sveltekit: Option<&str>) -> Option<(DocKind, Extractors, usize, Vec<String>)> {
    let mut sources = vec![(DocKind::NextData, body), (DocKind::Nuxt, body)];
    sources.extend(sveltekit.map(|s| (DocKind::Sveltekit, s)));
    sources.push((DocKind::Jsonld, body));
    sources
        .into_iter()
        .filter_map(|(kind, text)| match Document::read(kind, text) {
            Ok(Document::Json(v)) => json_cards(&v).map(|(e, n, ids)| (kind, e, n, ids)),
            _ => None,
        })
        .find(|(_, _, n, _)| *n >= 3)
}

pub async fn inspect(fetcher: &Fetcher, address: &str) -> Result<Report> {
    let address = address.trim().replacen("stremio://", "https://", 1);
    let address = if address.contains("://") { address } else { format!("https://{address}") };
    let allow_private = fetcher.access.allow_private;
    let start = crate::net::parse_url(&address, allow_private)?;
    let page = fetcher.get(&start, None).await?;
    let text = page.body.trim_start_matches('\u{feff}').trim_start();

    if text.starts_with("#EXTM3U") {
        let n = m3u::parse(text, &page.url).len();
        let name = start.host_str().unwrap_or("Playlist").to_string();
        return Ok(Report {
            kind: "m3u",
            blueprint: json!({"display_name": name, "base_url": start.as_str(), "headers": {}, "allow_private_network": allow_private}),
            name,
            base_url: start.to_string(),
            notes: vec![format!("M3U playlist with {n} entries.")],
            preview: Vec::new(),
        });
    }
    let parsed: Option<Value> = text.starts_with(['{', '[']).then(|| serde_json::from_str(text).ok()).flatten();
    if let Some(v) = &parsed
        && v["resources"].is_array()
        && v["id"].is_string()
    {
        let name = v["name"].as_str().unwrap_or("Add-on").to_string();
        let catalogs = v["catalogs"].as_array().map_or(0, Vec::len);
        let mut notes = vec![format!("Stremio add-on with {catalogs} catalogs.")];
        if v["resources"].as_array().is_some_and(|r| r.iter().any(|r| r == "stream" || r["name"] == "stream")) {
            notes.push("Direct links from this add-on are playable. Torrent entries are skipped.".into());
        } else {
            notes.push("This add-on has no streams of its own; other Stremio connections are asked for them.".into());
        }
        return Ok(Report {
            kind: "stremio",
            blueprint: json!({"display_name": name, "base_url": start.as_str(), "headers": {}, "allow_private_network": allow_private}),
            name,
            base_url: start.to_string(),
            notes,
            preview: Vec::new(),
        });
    }

    let mut draft = if let Some(v) = parsed { draft_json(&v, &start)? } else { draft_html(fetcher, &start, page).await? };
    draft.blueprint.allow_private_network = allow_private;
    draft.blueprint.headers = fetcher.access.headers.iter().cloned().collect();
    sample_title(fetcher, &mut draft).await;
    let Draft { blueprint, notes, preview, .. } = draft;
    Ok(Report {
        kind: "site",
        name: blueprint.display_name.clone(),
        base_url: blueprint.base_url.clone(),
        blueprint: serde_json::to_value(&blueprint)?,
        notes,
        preview,
    })
}

struct Draft {
    blueprint: Blueprint,
    notes: Vec<String>,
    preview: Vec<Card>,
}

fn new_blueprint(base: &Url, name: String) -> Blueprint {
    Blueprint {
        version: 1,
        base_url: base.origin().ascii_serialization(),
        display_name: name,
        media_types: vec![MediaType::Movie, MediaType::Tv],
        headers: BTreeMap::new(),
        allow_private_network: false,
        document: DocKind::Html,
        detail_document: None,
        endpoints: Endpoints::default(),
        extractors: Extractors::default(),
        stream_resolver: Resolver::DirectRegex,
    }
}

fn path_of(url: &Url) -> String {
    url[url::Position::BeforePath..url::Position::AfterQuery].to_string()
}

fn draft_json(v: &Value, start: &Url) -> Result<Draft> {
    let (extractors, n, _) = json_cards(v).ok_or_else(|| {
        AppError::Upstream("The address answers with JSON, but no list of titles was found in it. Fill in the blueprint by hand.".into())
    })?;
    let mut bp = new_blueprint(start, start.host_str().unwrap_or("API").to_string());
    bp.document = DocKind::Json;
    bp.endpoints.home = path_of(start);
    bp.extractors = extractors;
    bp.stream_resolver = Resolver::JsonApi;
    Ok(Draft {
        blueprint: bp,
        notes: vec![
            format!("JSON API with a list of {n} titles."),
            "Set detail_url_template and stream_url_template to the API's addresses for one title, for example /api/title/{id}.".into(),
        ],
        preview: Vec::new(),
    })
}

/// Everything read from the parsed landing page, which cannot be kept across an `await`.
struct Landing {
    bp: Blueprint,
    cards: usize,
    notes: Vec<String>,
    catalogs: BTreeMap<MediaType, String>,
    feed: Option<String>,
}

fn read_landing(page: &Page, sveltekit: Option<&str>) -> Landing {
    static FEEDS: LazyLock<Selector> =
        LazyLock::new(|| selector(r#"link[type="application/rss+xml"][href], link[type="application/atom+xml"][href]"#));
    let html = Html::parse_document(&page.body);
    let base = &page.url;
    let mut bp = new_blueprint(base, site_name(&html, base));
    bp.endpoints.home = path_of(base);
    let mut notes = Vec::new();
    let mut cards = 0;
    let from_html = html_cards(&html);
    let from_data = embedded_cards(&page.body, sveltekit);
    match (from_html, from_data) {
        (Some((e, n)), _) if n >= 6 => {
            notes.push(format!("Found {n} title cards in the page."));
            (bp.extractors, cards) = (e, n);
        }
        (_, Some((kind, e, n, ids))) => {
            let name = serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
            notes.push(format!("Found {n} titles in the page's embedded data ({name})."));
            let is_address = ids.first().is_some_and(|i| i.contains('/'));
            bp.endpoints.detail_url_template = if is_address { None } else { detail_template(&html, base, base, &ids) };
            if !is_address && bp.endpoints.detail_url_template.is_none() {
                notes.push("Set detail_url_template: no link in the page shows how title addresses are built.".into());
            }
            (bp.document, bp.extractors, cards) = (kind, e, n);
            // Title pages are read as HTML until the user points the rules at their data.
            bp.detail_document = Some(DocKind::Html);
        }
        (Some((e, n)), None) => {
            notes.push(format!("Found {n} title cards in the page."));
            (bp.extractors, cards) = (e, n);
        }
        (None, None) => {}
    }
    match search_template(&html, base, base) {
        Some((t, sure)) => {
            notes.push(if sure { format!("Search: {t}") } else { format!("Search address is a guess: {t}") });
            bp.endpoints.search_url_template = Some(t);
        }
        None => notes.push("No search form found. Add search_url_template if the site has a search.".into()),
    }
    let feed = html.select(&FEEDS).find_map(|l| base.join(l.value().attr("href")?).ok()).map(|u| path_of(&u));
    Landing { bp, cards, notes, catalogs: catalog_links(&html, base, base), feed }
}

/// Pages that probably list titles, linked from one that does not: a welcome page's "Enter" or "Browse".
fn list_pages(page: &Page) -> Vec<Url> {
    const NAMES: &[&str] = &["home", "browse", "discover", "explore", "catalog", "movies", "films", "watch", "all", "enter"];
    let html = Html::parse_document(&page.body);
    let mut out: Vec<Url> = Vec::new();
    let root = page.url.join("/").ok();
    let links = html.select(&LINKS).filter_map(|a| {
        let url = page.url.join(a.value().attr("href")?).ok()?;
        let last = url.path().trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_lowercase();
        let text = squeeze(&a.text().collect::<String>()).to_lowercase();
        (NAMES.contains(&last.as_str()) || NAMES.contains(&text.as_str())).then_some(url)
    });
    for mut url in links.chain(root) {
        url.set_fragment(None);
        if url.origin() == page.url.origin() && url != page.url && !out.contains(&url) {
            out.push(url);
        }
    }
    out.truncate(4);
    out
}

async fn draft_html(fetcher: &Fetcher, start: &Url, mut page: Page) -> Result<Draft> {
    let is_sveltekit = page.body.contains("__sveltekit") || page.body.contains("/_app/immutable/");
    let data = if is_sveltekit { fetcher.get(&sveltekit_url(&page.url), None).await.ok().map(|p| p.body) } else { None };
    let mut landing = read_landing(&page, data.as_deref());
    if landing.cards < 3 && fetcher.app.tools().browser.is_some() {
        // The list may only exist after scripts ran.
        if let Ok((body, url)) = fetcher.app.sniffer.render(&fetcher.app, start, None, fetcher.access.allow_private).await {
            let rendered = Page { url, content_type: "text/html".into(), body };
            let second = read_landing(&rendered, None);
            if second.cards >= 3 {
                landing = second;
                landing.bp.document = DocKind::Rendered;
                landing.notes.insert(0, "This site builds its pages with JavaScript, so lists are read through the headless browser. That is slower.".into());
                page = rendered;
            }
        }
    }
    if landing.cards < 3 {
        for url in list_pages(&page) {
            let Ok(other) = fetcher.get(&url, None).await else { continue };
            let mut second = read_landing(&other, None);
            if second.cards >= 3 {
                second.notes.insert(0, format!("The address you entered lists no titles, so {} is used.", path_of(&other.url)));
                (landing, page) = (second, other);
                break;
            }
        }
    }
    if landing.cards < 3
        && let Some(feed) = landing.feed.clone()
        && let Ok(p) = fetcher.get(&page.url.join(&feed).unwrap_or(page.url.clone()), None).await
        && Document::read(DocKind::Rss, &p.body).is_ok()
    {
        let rule = |s: &str| Some(Rule::from(s));
        landing.notes.insert(0, format!("Using the site's feed: {feed}"));
        landing.bp.document = DocKind::Rss;
        landing.bp.detail_document = Some(DocKind::Html);
        landing.bp.endpoints.home = feed;
        landing.bp.extractors = Extractors {
            cards: rule("json:items[*]"),
            id: rule("json:link"),
            title: rule("json:title"),
            poster: rule("json:image"),
            card_synopsis: rule("json:description"),
            ..Extractors::default()
        };
        landing.cards = 3;
    }
    let Landing { mut bp, cards, mut notes, catalogs, .. } = landing;
    if cards < 3 {
        notes.insert(0, "No list of titles was recognised. Set extractors.cards to the selector of one title card.".into());
    }
    if !catalogs.is_empty() {
        bp.media_types = catalogs.keys().copied().collect();
        let mut templates = BTreeMap::new();
        for (kind, path) in catalogs {
            let mut template = path.clone();
            if let Ok(url) = page.url.join(&path)
                && let Ok(p) = fetcher.get(&url, None).await
            {
                let html = Html::parse_document(&p.body);
                if let Some(t) = page_template(&html, &page.url, &p.url, &path) {
                    template = t;
                }
            }
            notes.push(format!("{} list: {template}", kind.as_str()));
            templates.insert(kind, template);
        }
        bp.endpoints.catalog_url_template = Some(CatalogTemplate::PerType(templates));
    }
    Ok(Draft { blueprint: bp, notes, preview: Vec::new() })
}

/// Opens the first title to learn about episodes and how the player gets its video.
async fn sample_title(fetcher: &Fetcher, draft: &mut Draft) {
    sample_first(fetcher, draft).await;
    sample_series(fetcher, draft).await;
}

/// The first title is often a film, which says nothing about episodes.
async fn sample_series(fetcher: &Fetcher, draft: &mut Draft) {
    let bp = &mut draft.blueprint;
    if bp.extractors.episodes.is_some() || bp.detail_kind() != DocKind::Html || bp.stream_resolver == Resolver::JsonApi {
        return;
    }
    let is_series = |c: &&Card| c.media_type != MediaType::Movie;
    let mut series = draft.preview.iter().find(is_series).cloned();
    if series.is_none()
        && let Some(kind) = [MediaType::Tv, MediaType::Anime].into_iter().find(|k| bp.catalog_url(*k, 1).is_some())
        && let Ok(p) = SiteProvider::new(fetcher.clone(), bp.clone())
        && let Ok(page) = p.catalog(kind, 1).await
    {
        series = page.items.into_iter().next();
    }
    let Some(card) = series else { return };
    let Ok(url) = bp.detail_url(&card.id) else { return };
    let Ok(page) = fetcher.get(&url, None).await else { return };
    let found = episode_rule(&Html::parse_document(&page.body), &page.url);
    if let Some((rule, n)) = found {
        draft.notes.push(format!("Found {n} episode links on \"{}\".", card.title));
        bp.extractors.episodes = Some(rule);
    }
}

async fn sample_first(fetcher: &Fetcher, draft: &mut Draft) {
    let Ok(provider) = SiteProvider::new(fetcher.clone(), draft.blueprint.clone()) else { return };
    match provider.home().await {
        Ok(feed) => draft.preview = feed.shelves.into_iter().flat_map(|s| s.items).take(12).collect(),
        Err(e) => {
            draft.notes.push(format!("Reading the list failed: {e}"));
            return;
        }
    }
    let bp = &mut draft.blueprint;
    if bp.stream_resolver == Resolver::JsonApi {
        return;
    }
    let Some(first) = draft.preview.first() else { return };
    let Ok(url) = bp.detail_url(&first.id) else { return };
    let Ok(mut page) = fetcher.get(&url, None).await else {
        draft.notes.push("The first title's page could not be opened, so episodes and streams are not set up.".into());
        return;
    };
    let mut guess = read_detail(&page);
    if bp.detail_kind() == DocKind::Html || bp.detail_kind() == DocKind::Rendered {
        let found = std::mem::take(&mut guess.extractors);
        let e = &mut bp.extractors;
        (e.detail_title, e.synopsis, e.genres, e.cast) = (found.detail_title, found.synopsis, found.genres, found.cast);
        if bp.document == DocKind::Rendered {
            bp.detail_document = Some(DocKind::Html);
        }
    }
    if let Some((rule, n)) = guess.episodes.take() {
        draft.notes.push(format!("Found {n} episode links on \"{}\".", first.title));
        let link = Rule::Any(vec![Rule::from("@href"), Rule::from("a@href")]).clone();
        let episode = {
            let html = Html::parse_document(&page.body);
            rule.nodes(Node::Html(html.root_element())).first().and_then(|n| link.first(*n))
        };
        bp.extractors.episodes = Some(rule);
        if let Some(url) = episode.and_then(|e| page.url.join(&e).ok())
            && let Ok(p) = fetcher.get(&url, None).await
        {
            page = p;
            guess = read_detail(&page);
        }
    }
    if guess.media > 0 {
        draft.notes.push("Stream addresses are readable in the page (direct_regex).".into());
        return;
    }
    let mut rules = Vec::new();
    if let Some(link) = guess.watch_link {
        rules.push(Rule::from(link));
    }
    if guess.frames > 0 {
        rules.push("iframe@src".into());
    }
    if !rules.is_empty() {
        bp.extractors.embed_or_stream_url = Some(if rules.len() == 1 { rules.remove(0) } else { Rule::Any(rules) });
        // Check with a real lookup whether the embedded player gives its address away. The sniffer is not
        // used for this, so inspecting stays quick.
        if let Ok(p) = SiteProvider::new(fetcher.clone(), bp.clone())
            && p.has_direct_stream(&page.url).await
        {
            draft.notes.push("Stream addresses are readable in the embedded player (direct_regex).".into());
            return;
        }
    }
    bp.stream_resolver = Resolver::HeadlessSniff;
    draft.notes.push(if fetcher.app.tools().browser.is_some() {
        "The player loads its video with JavaScript, so streams use the headless sniffer (headless_sniff).".into()
    } else {
        "The player loads its video with JavaScript. That needs Chrome, Edge or Brave on the PC, and none was found.".into()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movies(n: usize) -> String {
        (0..n)
            .map(|i| {
                format!(
                    r#"<div class="swiper-slide film-card x:y"><a href="/movie/title-{i}"><img src="data:image/gif;base64,R0" data-src="/p/{i}.webp" alt="poster"></a>
                    <div class="info"><a href="/movie/title-{i}" class="film-name">Title {i}</a><span class="quality">HD</span><span>200{}</span></div></div>"#,
                    i % 10
                )
            })
            .collect()
    }

    #[test]
    fn repeating_cards_are_recognised() {
        let html = format!(
            r#"<header><a href="/"><img src="/logo.png"></a><a href="/login"><img src="u.png"></a></header><main><h2>New</h2><div class="row">{}</div></main>"#,
            movies(12)
        );
        let doc = Html::parse_document(&html);
        let (e, n) = html_cards(&doc).unwrap();
        assert_eq!(n, 12);
        assert_eq!(e.cards, Some("div.film-card".into()));
        assert_eq!(e.title, Some("[class*=\"name\"]".into()));
        assert_eq!(e.poster, Some("img@data-src".into()));
        assert_eq!(e.badge, Some("[class*=\"quality\"]".into()));
        assert!(e.year.is_some());
    }

    #[test]
    fn cards_without_classes_fall_back_to_the_link_prefix() {
        let html: String = (0..8).map(|i| format!(r#"<li><a href="/film/{i}/x"><img src="{i}.jpg" alt="Film {i}"></a></li>"#)).collect();
        let doc = Html::parse_document(&format!("<ul>{html}</ul>"));
        let (e, n) = html_cards(&doc).map_or_else(|| panic!("no cards"), |x| x);
        assert_eq!((n, e.title), (8, Some("img@alt".into())));
    }

    #[test]
    fn titles_next_to_the_link_are_found() {
        let html: String = (0..8)
            .map(|i| format!(r#"<div class="film-card"><a href="/movie/{i}"><img src="/{i}.jpg" alt=""></a><h3>Film {i}</h3></div>"#))
            .collect();
        let (e, n) = html_cards(&Html::parse_document(&html)).unwrap();
        assert_eq!((e.cards, n), (Some("div.film-card".into()), 8));
        assert_eq!(e.title, Some("h1, h2, h3, h4, h5, h6".into()));
    }

    #[test]
    fn json_lists() {
        let v = json!({"menu": [{"name": "Home", "url": "/"}, {"name": "About", "url": "/a"}],
            "sections": [{"items": [{"id": 1, "title": "A", "poster_path": "/a.jpg", "release_date": "2001-01-01"}, {"id": 2, "title": "B", "poster_path": "/b.jpg", "release_date": "2002-01-01"}]},
                         {"items": [{"id": 3, "title": "C", "poster_path": "/c.jpg", "release_date": "2003-01-01"}, {"id": 4, "title": "D", "poster_path": "/d.jpg", "release_date": "2004-01-01"}]}]});
        let (e, n, ids) = json_cards(&v).unwrap();
        assert_eq!(e.cards, Some("json:sections[*].items[*]".into()));
        assert_eq!((n, ids.as_slice()), (4, ["1", "2", "3", "4"].map(String::from).as_slice()));
        assert_eq!(e.poster.unwrap().first(Node::Json(&json!({"poster_path": "/a.jpg"}))).as_deref(), Some("https://image.tmdb.org/t/p/w500/a.jpg"));
    }

    #[test]
    fn search_forms_navigation_and_paging() {
        let base = Url::parse("https://a.test/").unwrap();
        let doc = Html::parse_document(
            r#"<nav><a href="/movies">Movies</a><a href="/browse?type=series">TV Shows</a><a href="https://a.test/anime/">Anime</a></nav>
            <form action="/newsletter" method="post"><input type="text" name="q"></form><form action="/find"><input type="text" name="keyword"></form>
            <a href="/movies?sort=new&page=2">2</a><a href="/anime/page/2/">2</a>"#,
        );
        assert_eq!(search_template(&doc, &base, &base), Some(("/find?keyword={query}".into(), true)));
        let c = catalog_links(&doc, &base, &base);
        assert_eq!(c[&MediaType::Movie], "/movies");
        assert_eq!(c[&MediaType::Tv], "/browse?type=series");
        assert_eq!(page_template(&doc, &base, &base, "/movies").as_deref(), Some("/movies?sort=new&page={page}"));
        assert_eq!(page_template(&doc, &base, &base, "/anime/").as_deref(), Some("/anime/page/{page}/"));
    }

    #[test]
    fn search_from_schema_org() {
        let base = Url::parse("https://a.test/").unwrap();
        let doc = Html::parse_document(
            r#"<script type="application/ld+json">{"potentialAction":{"target":"https://a.test/s?q={search_term_string}"}}</script>"#,
        );
        assert_eq!(search_template(&doc, &base, &base), Some(("/s?q={query}".into(), true)));
    }

    #[test]
    fn title_addresses_from_ids() {
        let base = Url::parse("https://a.test/").unwrap();
        let doc = Html::parse_document(r#"<a href="/title/one-1?ref=home">x</a>"#);
        assert_eq!(detail_template(&doc, &base, &base, &["zero".into(), "one-1".into()]).as_deref(), Some("/title/{id}"));
    }

    #[test]
    fn episodes_ignore_navigation() {
        let page = Url::parse("https://a.test/show/x").unwrap();
        let doc = Html::parse_document(
            r#"<nav><a href="/episodes">Latest</a></nav><a href="/show/x/episode-1">1</a><a href="/show/x/episode-2">2</a>"#,
        );
        let (rule, n) = episode_rule(&doc, &page).unwrap();
        assert_eq!((rule, n), ("a[href*=\"/episode\"]".into(), 2));
    }
}
