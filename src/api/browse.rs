//! Home, catalog, search and title pages.

use super::find_source;
use crate::{
    db::{NextEpisode, Progress},
    error::{AppError, Result},
    providers::{
        self, Browse, CatalogPage, Card, Episode, HomeFeed, MediaDetails, MediaType, Shelf, Source, provider,
        seasons::{SeasonEntry, series_name},
    },
    profiles::Viewer,
    state::App,
    suggest::{Suggestions, suggest, votes},
    titles::Origin,
};
use axum::{
    Json,
    extract::{Query, State},
};
use futures::future::join_all;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::HashSet,
    future::Future,
    time::Duration,
};

const FRESH: Duration = Duration::from_secs(600);
/// Older answers are still shown while a new one is fetched.
const STALE: Duration = Duration::from_secs(6 * 3600);
/// How long the home page waits for slow sites before showing the rest.
const HOME_WAIT: Duration = Duration::from_secs(5);
const SOURCE_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Serialize)]
pub struct SourceError {
    source: String,
    message: String,
}

async fn cached<T, F>(app: &App, key: String, load: F) -> Result<T>
where
    T: Serialize + DeserializeOwned,
    F: Future<Output = Result<T>>,
{
    if let Some(hit) = app.cache.get(&key, FRESH) {
        return Ok(hit);
    }
    let value = in_time(load).await?;
    app.cache.put(key, &value);
    Ok(value)
}

pub async fn list_sources(State(app): State<App>) -> Result<Json<Vec<Source>>> {
    Ok(Json(providers::sources(&app)?))
}

fn feed_key(source: &str) -> String {
    format!("{source}:home")
}

async fn load_feed(app: App, source: Source) -> Result<HomeFeed> {
    let key = feed_key(&source.id);
    if !app.begin(&key) {
        return Err(AppError::Busy("Already loading".into()));
    }
    let result = async {
        let mut feed = in_time(async { provider(&app, &source.id)?.home().await }).await?;
        for c in feed.shelves.iter_mut().flat_map(|s| s.items.iter_mut()) {
            providers::present(&app, &source.id, &source.name, c);
        }
        let shown: Vec<Card> = feed.shelves.iter().flat_map(|s| s.items.iter().cloned()).collect();
        app.db.note_titles(&shown, Origin::Elsewhere)?;
        app.cache.put(key.clone(), &feed);
        Ok(feed)
    }
    .await;
    app.end(&key);
    result
}

#[derive(Serialize)]
pub struct Home {
    /// No connection and no folder yet: show the welcome card.
    empty: bool,
    continue_watching: Vec<Progress>,
    suggestions: Suggestions,
    hero: Vec<Card>,
    shelves: Vec<Shelf>,
    /// Sources still loading; the page asks again shortly.
    pending: Vec<String>,
    errors: Vec<SourceError>,
}

/// Takes one card of each list in turn, without repeats.
fn interleave(lists: Vec<Vec<Card>>, max: usize) -> Vec<Card> {
    let mut iters: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    while out.len() < max && !iters.is_empty() {
        iters.retain_mut(|it| match it.next() {
            Some(c) => {
                if out.len() < max && seen.insert((c.source_id.clone(), c.id.clone())) {
                    out.push(c);
                }
                true
            }
            None => false,
        });
    }
    out
}

fn compose(feeds: Vec<(Source, HomeFeed)>) -> (Vec<Card>, Vec<Shelf>) {
    let feeds: Vec<_> = feeds.into_iter().filter(|(_, f)| f.shelves.iter().any(|s| !s.items.is_empty())).collect();
    let all: Vec<Vec<Card>> =
        feeds.iter().map(|(_, f)| f.shelves.iter().flat_map(|s| s.items.iter().cloned()).collect()).collect();

    // Wide artwork and a description make the best banner.
    let quality = |c: &Card| u8::from(c.backdrop.is_some()) * 2 + u8::from(c.synopsis.is_some());
    let ranked = all.iter().map(|list| {
        let mut l: Vec<Card> = list.iter().filter(|c| c.poster.is_some() || c.backdrop.is_some()).take(30).cloned().collect();
        l.sort_by_key(|c| std::cmp::Reverse(quality(c)));
        l
    });
    let hero = interleave(ranked.collect(), 5);

    let mut shelves = Vec::new();
    // With a single source its own shelves already show everything.
    if feeds.len() > 1 {
        let heads = all.iter().map(|l| l.iter().take(12).cloned().collect()).collect();
        shelves.push(Shelf { title: "Trending & Featured".into(), items: interleave(heads, 40) });
        for (kind, title) in [(MediaType::Movie, "Movies"), (MediaType::Tv, "TV Series"), (MediaType::Anime, "Anime")] {
            let lists: Vec<Vec<Card>> =
                all.iter().map(|l| l.iter().filter(|c| c.media_type == kind).cloned().collect::<Vec<_>>()).filter(|l| !l.is_empty()).collect();
            // From one source only it would repeat that source's shelf.
            if lists.len() > 1 {
                shelves.push(Shelf { title: title.into(), items: interleave(lists, 40) });
            }
        }
    }
    let many = feeds.len() > 1;
    for (source, feed) in feeds {
        let keep = if many { 3 } else { 10 };
        for s in feed.shelves.into_iter().filter(|s| !s.items.is_empty()).take(keep) {
            let title = if source.kind == "local" {
                // A folder is often called "Movies", like the shelf of all films.
                format!("Local Library • {}", source.name)
            } else if s.title == source.name || s.title.is_empty() { source.name.clone() } else { format!("{} • {}", source.name, s.title) };
            shelves.push(Shelf { title, items: s.items });
        }
    }
    (hero, shelves)
}

/// The episode after `id`, named as on the title page.
fn next_episode(d: &MediaDetails, id: &str) -> Option<NextEpisode> {
    let all: Vec<(i32, &Episode)> = d.seasons.iter().flat_map(|s| s.episodes.iter().map(|e| (s.number, e))).collect();
    let (season, e) = all.get(all.iter().position(|(_, e)| e.id == id)? + 1)?;
    let place = match season {
        0 => "Special ".to_string(),
        n if d.seasons.len() > 1 => format!("S{n} E"),
        _ => "Episode ".to_string(),
    };
    let title = e.title.as_ref().map_or(String::new(), |t| format!(" · {t}"));
    let picture = e.thumbnail.as_ref().or(d.card.backdrop.as_ref()).or(d.card.poster.as_ref());
    Some(NextEpisode { id: e.id.clone(), label: format!("{place}{}{title}", e.number), poster_url: picture.map(|p| p.replace("w=1280", "w=480")) })
}

/// Looks up what comes after finished episodes where nobody has noted it: those finished with an older version, and
/// series that had no further episode then. Each title is asked for once in a while, and a slow site does not hold up
/// the page.
async fn look_ahead(app: &App, profile: i64) {
    let unknown = app.db.next_unknown(profile, 40).unwrap_or_default().into_iter().filter(|p| {
        let key = format!("next:{}:{}", p.source_id, p.item_id);
        let waits = app.cache.get::<bool>(&key, STALE).is_some();
        if !waits {
            app.cache.put(key, &true);
        }
        !waits
    });
    let work: Vec<_> = unknown
        .take(5)
        .map(|p| {
            let app = app.clone();
            tokio::spawn(async move {
                let Ok(s) = find_source(&app, &p.source_id) else { return };
                let Ok(d) = load_details(&app, &s, &p.item_id).await else { return };
                if let Some(next) = next_episode(&d, &p.episode_id) {
                    let _ = app.db.set_next(&p, &next);
                }
            })
        })
        .collect();
    let _ = tokio::time::timeout(Duration::from_secs(2), join_all(work)).await;
}

/// "Suggested for you" and "Because you watched", computed anew when something else was watched or some time has passed.
fn suggestions(app: &App, profile: i64) -> Result<Suggestions> {
    let history = app.db.history(profile)?;
    let listed: Vec<_> = app.db.my_list(profile)?.into_iter().map(|e| (e.source_id, e.item_id, e.title)).collect();
    let last = history.first().map_or(0, |p| p.updated_at / 600);
    let key = format!("suggest:{profile}:{}:{last}:{}", history.len(), listed.len());
    if let Some(s) = app.cache.get(&key, FRESH) {
        return Ok(s);
    }
    let ids: Vec<String> = providers::sources(app)?.into_iter().map(|s| s.id).collect();
    let now = crate::db::now();
    let s = suggest(&app.db.known_titles(&ids)?, &votes(&history, &listed, now), now, 20);
    app.cache.forget(&format!("suggest:{profile}:"));
    app.cache.put(key, &s);
    Ok(s)
}

pub async fn home(State(app): State<App>, Viewer(profile): Viewer) -> Result<Json<Home>> {
    app.touch();
    let sources = providers::sources(&app)?;
    look_ahead(&app, profile).await;
    let (mut feeds, mut pending, mut errors) = (Vec::new(), Vec::new(), Vec::new());
    let mut waiting = Vec::new();
    for s in &sources {
        let key = feed_key(&s.id);
        let old: Option<HomeFeed> = app.cache.get(&key, STALE);
        let fresh = app.cache.get::<serde_json::Value>(&key, FRESH).is_some();
        let task = (!fresh).then(|| tokio::spawn(load_feed(app.clone(), s.clone())));
        match old {
            Some(feed) => feeds.push((s.clone(), feed)),
            None => waiting.push((s.clone(), task)),
        }
    }
    let deadline = tokio::time::Instant::now() + HOME_WAIT;
    for (s, task) in waiting {
        let Some(task) = task else { continue };
        match tokio::time::timeout_at(deadline, task).await {
            Ok(Ok(Ok(feed))) => feeds.push((s, feed)),
            Ok(Ok(Err(AppError::Busy(_)))) | Err(_) => pending.push(s.name),
            Ok(Ok(Err(e))) => errors.push(SourceError { source: s.name, message: e.to_string() }),
            Ok(Err(e)) => errors.push(SourceError { source: s.name, message: e.to_string() }),
        }
    }
    let order = |id: &str| sources.iter().position(|s| s.id == id);
    feeds.sort_by_key(|(s, _)| order(&s.id));
    let (hero, shelves) = compose(feeds);
    let suggestions = {
        let app = app.clone();
        tokio::task::spawn_blocking(move || suggestions(&app, profile)).await.map_err(|e| AppError::Internal(e.to_string()))??
    };
    Ok(Json(Home { empty: sources.is_empty(), continue_watching: app.db.continue_watching(profile, 20)?, suggestions, hero, shelves, pending, errors }))
}

#[derive(Deserialize)]
pub struct CatalogQuery {
    #[serde(default)]
    r#type: MediaType,
    /// Empty means all sources.
    #[serde(default)]
    source: String,
    page: Option<u32>,
    genre: Option<String>,
    sort: Option<String>,
}

#[derive(Serialize)]
pub struct Listing {
    #[serde(flatten)]
    page: CatalogPage,
    errors: Vec<SourceError>,
}

fn merge(results: Vec<(Source, Result<CatalogPage>)>, page: u32, sort: Option<&str>) -> Result<Listing> {
    let mut errors = Vec::new();
    let mut lists = Vec::new();
    let mut out = CatalogPage { page, ..CatalogPage::default() };
    let single = results.len() == 1;
    for (s, r) in results {
        match r {
            Ok(p) => {
                out.has_more |= p.has_more;
                out.genres.extend(p.genres);
                lists.push(p.items);
            }
            Err(e) if single => return Err(e),
            Err(e) => errors.push(SourceError { source: s.name, message: e.to_string() }),
        }
    }
    out.items = interleave(lists, 200);
    providers::sort_cards(&mut out.items, sort);
    out.genres.sort_by_key(|g| g.to_lowercase());
    out.genres.dedup_by_key(|g| g.to_lowercase());
    Ok(Listing { page: out, errors })
}

fn present_page(app: &App, s: &Source, mut p: CatalogPage, origin: Origin) -> CatalogPage {
    for c in &mut p.items {
        providers::present(app, &s.id, &s.name, c);
    }
    let _ = app.db.note_titles(&p.items, origin);
    p
}

fn chosen(app: &App, source: &str) -> Result<Vec<Source>> {
    if source.is_empty() { providers::sources(app) } else { Ok(vec![find_source(app, source)?]) }
}

async fn in_time<T>(load: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(SOURCE_TIMEOUT, load).await.map_err(|_| AppError::Upstream("The site took too long to answer".into()))?
}

// The three `fetch_...` always ask the source. What is read ahead must not push the pages people look at out of the cache.

/// One list of one source, as the page of a kind shows it.
pub async fn fetch_catalog(app: &App, source: &str, browse: &Browse) -> Result<CatalogPage> {
    let s = find_source(app, source)?;
    // A list narrowed to one genre or sorted in another way does not tell what stands where.
    let whole = browse.genre.is_none() && browse.sort.is_none();
    let origin = if whole { Origin::List((browse.page as usize - 1) * 100) } else { Origin::Elsewhere };
    in_time(async { Ok(present_page(app, &s, provider(app, &s.id)?.browse(browse).await?, origin)) }).await
}

pub async fn fetch_search(app: &App, source: &str, text: &str, page: u32) -> Result<CatalogPage> {
    let s = find_source(app, source)?;
    in_time(async { Ok(present_page(app, &s, provider(app, &s.id)?.search(text, page).await?, Origin::Elsewhere)) }).await
}

pub async fn fetch_details(app: &App, s: &Source, item: &str) -> Result<MediaDetails> {
    let load = async {
        let mut d = provider(app, &s.id)?.details(item).await?;
        providers::present_details(app, &s.id, &s.name, &mut d);
        app.db.note_titles(std::slice::from_ref(&d.card), Origin::OwnPage)?;
        app.db.note_titles(&d.related, Origin::Elsewhere)?;
        Ok(d)
    };
    in_time(load).await
}

pub async fn catalog(State(app): State<App>, Query(q): Query<CatalogQuery>) -> Result<Json<Listing>> {
    app.touch();
    let page = q.page.unwrap_or(1).clamp(1, 1000);
    let mut sources = chosen(&app, &q.source)?;
    if q.source.is_empty() {
        sources.retain(|s| s.media_types.contains(&q.r#type));
    }
    let browse = Browse {
        media_type: q.r#type,
        page,
        genre: q.genre.filter(|g| !g.is_empty()),
        sort: q.sort.filter(|s| !s.is_empty()),
    };
    let work = sources.into_iter().map(|s| {
        let (app, browse) = (&app, &browse);
        async move {
            let key = format!("{}:catalog:{browse:?}", s.id);
            let result = cached(app, key, fetch_catalog(app, &s.id, browse)).await;
            (s, result)
        }
    });
    let results = join_all(work).await;
    Ok(Json(merge(results, page, browse.sort.as_deref())?))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
    #[serde(default)]
    source: String,
    page: Option<u32>,
}

pub async fn search(State(app): State<App>, Query(q): Query<SearchQuery>) -> Result<Json<Listing>> {
    let text = q.q.trim().to_string();
    let page = q.page.unwrap_or(1).clamp(1, 100);
    if text.is_empty() {
        return Ok(Json(Listing { page: CatalogPage { page, ..CatalogPage::default() }, errors: Vec::new() }));
    }
    let work = chosen(&app, &q.source)?.into_iter().map(|s| {
        let (app, text) = (&app, &text);
        async move {
            let key = format!("{}:search:{page}:{}", s.id, text.to_lowercase());
            let load = fetch_search(app, &s.id, text, page);
            let result = cached(app, key, load).await;
            (s, result)
        }
    });
    let results = join_all(work).await;
    Ok(Json(merge(results, page, None)?))
}

#[derive(Deserialize)]
pub struct ItemQuery {
    pub source: String,
    pub item: String,
}

#[derive(Serialize)]
pub struct TitlePage {
    #[serde(flatten)]
    details: MediaDetails,
    in_my_list: bool,
    /// Newest first; also carries the watched checkmarks.
    progress: Vec<Progress>,
}

async fn load_details(app: &App, s: &Source, item: &str) -> Result<MediaDetails> {
    cached(app, format!("{}:details:{item}", s.id), fetch_details(app, s, item)).await
}

/// Seasons, OVAs and films of the same series that the source lists as separate titles.
pub async fn seasons(State(app): State<App>, Query(q): Query<ItemQuery>) -> Result<Json<Vec<SeasonEntry>>> {
    let s = find_source(&app, &q.source)?;
    let current = load_details(&app, &s, &q.item).await?.card;
    let name = series_name(&current.title);
    let load = fetch_search(&app, &s.id, &name, 1);
    // The same key as an ordinary search. A source without a search simply has no selector.
    let found = cached(&app, format!("{}:search:1:{}", s.id, name.to_lowercase()), load).await;
    Ok(Json(providers::seasons::seasons(&current, &found.map(|p| p.items).unwrap_or_default())))
}

pub async fn details(State(app): State<App>, Viewer(profile): Viewer, Query(q): Query<ItemQuery>) -> Result<Json<TitlePage>> {
    app.touch();
    let s = find_source(&app, &q.source)?;
    let details = load_details(&app, &s, &q.item).await?;
    Ok(Json(TitlePage {
        in_my_list: app.db.in_my_list(profile, &q.source, &q.item),
        progress: app.db.item_progress(profile, &q.source, &q.item)?,
        details,
    }))
}

#[derive(Deserialize)]
pub struct MatchQuery {
    source: String,
    title: String,
    year: Option<i32>,
}

#[derive(Serialize)]
pub struct Match {
    source_id: String,
    source_name: String,
    item_id: String,
}

/// Letters and digits only, so punctuation and case do not matter.
fn normal(title: &str) -> String {
    title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The same title in other sources, for the server switcher.
pub async fn crossmatch(State(app): State<App>, Query(q): Query<MatchQuery>) -> Result<Json<Vec<Match>>> {
    let wanted = normal(&q.title);
    if wanted.is_empty() {
        return Ok(Json(Vec::new()));
    }
    let others = providers::sources(&app)?.into_iter().filter(|s| s.id != q.source);
    let work = others.map(|s| {
        let (app, q, wanted) = (&app, &q, &wanted);
        async move {
            let load = async { provider(app, &s.id)?.search(&q.title, 1).await };
            let page = tokio::time::timeout(Duration::from_secs(10), load).await.ok()?.ok()?;
            let same = |c: &Card| {
                normal(&c.title) == *wanted && q.year.zip(c.year).is_none_or(|(a, b)| (a - b).abs() <= 1)
            };
            let hit = page.items.into_iter().find(same)?;
            Some(Match { source_id: s.id, source_name: s.name, item_id: hit.id })
        }
    });
    Ok(Json(join_all(work).await.into_iter().flatten().collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::Season;

    fn cards(source: &str, n: usize, kind: MediaType) -> Vec<Card> {
        (0..n)
            .map(|i| Card { id: i.to_string(), title: format!("{source}{i}"), source_id: source.into(), media_type: kind, poster: Some("/p".into()), ..Card::default() })
            .collect()
    }

    fn source(id: &str) -> Source {
        Source { id: id.into(), name: id.to_uppercase(), kind: "site".into(), media_types: vec![] }
    }

    #[test]
    fn interleaving() {
        let got = interleave(vec![cards("a", 3, MediaType::Movie), cards("b", 1, MediaType::Movie)], 3);
        assert_eq!(got.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["a0", "b0", "a1"]);
    }

    #[test]
    fn shared_shelves_need_more_than_one_source() {
        let feed = |s: &str, kind| HomeFeed { shelves: vec![Shelf { title: "New".into(), items: cards(s, 4, kind) }] };
        let (hero, one) = compose(vec![(source("a"), feed("a", MediaType::Movie))]);
        assert_eq!((hero.len(), one.len(), one[0].title.as_str()), (4, 1, "A • New"));
        let (_, two) = compose(vec![
            (source("a"), feed("a", MediaType::Movie)),
            (source("b"), feed("b", MediaType::Movie)),
            (source("c"), HomeFeed::default()),
        ]);
        let titles: Vec<_> = two.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Trending & Featured", "Movies", "A • New", "B • New"]);
    }

    #[test]
    fn what_comes_after_an_episode() {
        let ep = |id: &str, number, title: Option<&str>| Episode { id: id.into(), number, title: title.map(Into::into), thumbnail: None };
        let season = |number, episodes| Season { number, title: format!("Season {number}"), episodes };
        let card = Card { backdrop: Some("/api/proxy/image?w=1280".into()), ..Card::default() };
        let mut d = MediaDetails { card, seasons: vec![season(1, vec![ep("a", 1, None), ep("b", 2, Some("Salt"))])], ..MediaDetails::default() };
        let next = next_episode(&d, "a").unwrap();
        assert_eq!((next.id.as_str(), next.label.as_str(), next.poster_url.as_deref()), ("b", "Episode 2 · Salt", Some("/api/proxy/image?w=480")));
        assert_eq!(next_episode(&d, "b"), None);
        assert_eq!(next_episode(&d, "gone"), None);
        d.seasons.push(season(2, vec![ep("c", 1, None)]));
        assert_eq!(next_episode(&d, "b").unwrap().label, "S2 E1");
    }

    #[test]
    fn titles_are_compared_loosely() {
        assert_eq!(normal("The Film: Part 2!"), normal("the film - part 2"));
    }
}
