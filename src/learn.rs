//! Lets Rustflix get to know the titles of its sources, so that filters and suggestions have something to work with.
//!
//! Lists name a title but rarely its genres or season; those stand on its own page. So while somebody uses Rustflix, one
//! page every few seconds is read in the background, the titles someone has watched or listed first. While somebody waits
//! at a filter, the titles that may fit it are read first and faster, and the lists of the sources further ahead. Nobody at
//! home, nothing to read, a film being converted: then it rests. A source that stops answering is left alone for a while,
//! because reading ahead must never spoil watching.

use crate::{
    api::{fetch_catalog, fetch_details, fetch_search},
    error::Result,
    providers::{self, Browse, MediaType, Source, provider},
    state::App,
    titles::Filter,
};
use futures::future::{join, join_all};
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};
use tracing::debug;

/// Between two pages, and how many are read at once while somebody waits. A phone takes it slower.
const PAUSE: Duration = Duration::from_secs(if cfg!(target_os = "android") { 9 } else { 4 });
const BRISK: Duration = Duration::from_millis(700);
const AT_ONCE: usize = 2;
/// After so many failures in a row, a source gets a break.
const PATIENCE: u32 = 3;
const BREAK: Duration = Duration::from_secs(10 * 60);
/// A page with filters asks every few seconds. Without a question for this long, nobody waits any more.
const WAITING: Duration = Duration::from_secs(15);
const IN_USE: Duration = Duration::from_secs(20 * 60);
/// So many pages of each list are read at a time, and with few titles left to check the next ones.
const AHEAD: u32 = 4;
const ENOUGH: usize = 30;
const DEEPEST: u32 = 60;
/// Enough for an order such as "Best rated".
const SHALLOW: u32 = 8;
const LIST_AGE: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone, PartialEq)]
enum Task {
    List(String, MediaType, u32),
    Search(String, String),
}

/// How far a list has been read, and since when.
struct Depth {
    pages: u32,
    end: bool,
    at: Instant,
}

/// What is to be read next.
#[derive(Default)]
pub struct Reader {
    tasks: VecDeque<Task>,
    depth: HashMap<(String, MediaType), Depth>,
    searched: HashMap<(String, String), Instant>,
    wish: Option<(Filter, Instant)>,
    /// Failures in a row for each source, and when the last one was.
    trouble: HashMap<String, (u32, Instant)>,
}

impl Reader {
    fn waiting(&self) -> Option<Filter> {
        self.wish.as_ref().filter(|(_, at)| at.elapsed() < WAITING).map(|(f, _)| f.clone())
    }

    fn note(&mut self, source: &str, worked: bool) {
        if worked {
            self.trouble.remove(source);
        } else {
            let t = self.trouble.entry(source.to_string()).or_insert((0, Instant::now()));
            *t = (t.0 + 1, Instant::now());
            if t.0 >= PATIENCE {
                self.tasks.retain(|t| !matches!(t, Task::List(s, ..) | Task::Search(s, _) if s == source));
            }
        }
    }

    fn resting(&self, source: &str) -> bool {
        self.trouble.get(source).is_some_and(|(times, at)| *times >= PATIENCE && at.elapsed() < BREAK)
    }

    fn go_deeper(&mut self, sources: &[Source], filter: &Filter) {
        let deepest = if filter.needs_pages() { DEEPEST } else { SHALLOW };
        let kinds = filter.r#type.map_or_else(|| vec![MediaType::Movie, MediaType::Tv, MediaType::Anime], |k| vec![k]);
        let wanted = |s: &&Source| filter.source.is_empty() || filter.source == s.id;
        self.depth.retain(|_, d| d.at.elapsed() < LIST_AGE);
        let mut next = Vec::new();
        for s in sources.iter().filter(wanted) {
            for kind in kinds.iter().filter(|k| s.media_types.contains(k)) {
                let from = match self.depth.get(&(s.id.clone(), *kind)) {
                    Some(d) if d.end => continue,
                    Some(d) => d.pages,
                    None => 0,
                };
                next.extend((from + 1..=(from + AHEAD).min(deepest)).map(|page| (page, s.id.clone(), *kind)));
            }
        }
        // The first pages of all sources before the second ones.
        next.sort_by_key(|(page, ..)| *page);
        self.tasks.extend(next.into_iter().map(|(page, source, kind)| Task::List(source, kind, page)));
    }

    /// The sources themselves know best which titles have a word in their name.
    fn search(&mut self, sources: &[Source], words: &str) {
        for s in sources {
            let key = (s.id.clone(), words.to_string());
            if self.searched.get(&key).is_none_or(|at| at.elapsed() > LIST_AGE) {
                self.searched.insert(key, Instant::now());
                self.tasks.push_front(Task::Search(s.id.clone(), words.to_string()));
            }
        }
    }
}

/// What somebody at a filter may still expect.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Outlook {
    /// Titles that may fit, but whose page has not been read yet.
    pub unread: usize,
    /// More may turn up within seconds, so it is worth asking again.
    pub learning: bool,
}

/// Sources that may be read ahead. Those that need a whole browser for each page are left alone.
fn readable(app: &App) -> Vec<Source> {
    let all = providers::sources(app).unwrap_or_default();
    all.into_iter().filter(|s| !app.reader().resting(&s.id) && provider(app, &s.id).is_ok_and(|p| !p.needs_browser())).collect()
}

/// Those whose title pages say more than their lists.
fn with_pages(app: &App, sources: &[Source]) -> Vec<String> {
    sources.iter().filter(|s| provider(app, &s.id).is_ok_and(|p| !p.lists_say_all())).map(|s| s.id.clone()).collect()
}

/// Somebody looks for titles like these. Has to be called again every few seconds for as long as they wait.
pub fn want(app: &App, filter: &Filter) -> Result<Outlook> {
    let sources = readable(app);
    let unread = if filter.needs_pages() { app.db.unread_titles(&with_pages(app, &sources), filter, 0)?.1 } else { 0 };
    let words = filter.q.trim().to_lowercase();
    let mut r = app.reader();
    // What an earlier filter asked for is of no use now.
    if r.waiting().is_none_or(|w| (w.r#type, &w.source) != (filter.r#type, &filter.source)) {
        r.tasks.clear();
    }
    r.wish = Some((filter.clone(), Instant::now()));
    if words.chars().count() > 1 {
        r.search(&sources, &words);
    } else if r.tasks.is_empty() && unread < ENOUGH {
        r.go_deeper(&sources, filter);
    }
    Ok(Outlook { unread, learning: unread > 0 || !r.tasks.is_empty() })
}

pub fn spawn(app: &App) {
    let app = app.clone();
    tokio::spawn(async move {
        loop {
            let pause = if app.reader().waiting().is_some() { BRISK } else { PAUSE };
            // In small steps, so that somebody who opens a filter does not wait for the end of a long pause.
            let since = Instant::now();
            while since.elapsed() < pause {
                tokio::time::sleep(BRISK).await;
                if app.reader().waiting().is_some() {
                    break;
                }
            }
            if app.idle() < IN_USE && app.transcoder.running().await == 0 {
                step(&app).await;
            }
        }
    });
}

async fn run(app: &App, task: Task) {
    match task {
        Task::Search(source, words) => {
            // Some sources have no search, which is no failure.
            if let Err(e) = fetch_search(app, &source, &words, 1).await {
                debug!("search in {source}: {e}");
            }
        }
        Task::List(source, kind, page) => {
            let listed = fetch_catalog(app, &source, &Browse { media_type: kind, page, genre: None, sort: None }).await;
            if let Err(e) = &listed {
                debug!("list {page} of {source}: {e}");
            }
            let more = listed.as_ref().is_ok_and(|p| p.has_more);
            let mut r = app.reader();
            r.note(&source, listed.is_ok());
            let d = r.depth.entry((source.clone(), kind)).or_insert(Depth { pages: 0, end: false, at: Instant::now() });
            d.pages = d.pages.max(page);
            if !more {
                d.end = true;
                r.tasks.retain(|t| !matches!(t, Task::List(s, k, _) if *s == source && *k == kind));
            }
        }
    }
}

async fn read_page(app: &App, sources: &[Source], source: &str, item: &str) {
    let Some(s) = sources.iter().find(|s| s.id == source) else { return };
    let read = fetch_details(app, s, item).await;
    if let Err(e) = &read {
        debug!("page of {item}: {e}");
        let _ = app.db.title_unreadable(source, item);
    }
    app.reader().note(source, read.is_ok());
}

/// Reads the next title page, or a list and a few pages at once while somebody waits.
pub async fn step(app: &App) {
    let sources = readable(app);
    let ids = with_pages(app, &sources);
    let waiting = app.reader().waiting();
    let Some(filter) = waiting else {
        app.reader().tasks.clear();
        for (source, item) in app.db.titles_to_read(&ids, 1).unwrap_or_default() {
            read_page(app, &sources, &source, &item).await;
        }
        return;
    };
    let task = app.reader().tasks.pop_front();
    let pages = if filter.needs_pages() { app.db.unread_titles(&ids, &filter, AT_ONCE).unwrap_or_default().0 } else { Vec::new() };
    let list = async {
        if let Some(t) = task {
            run(app, t).await;
        }
    };
    join(list, join_all(pages.iter().map(|(source, item)| read_page(app, &sources, source, item)))).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_in_trouble_gets_a_break() {
        let mut r = Reader::default();
        for task in [Task::List("a".into(), MediaType::Tv, 1), Task::Search("a".into(), "x".into()), Task::List("b".into(), MediaType::Tv, 1)] {
            r.tasks.push_back(task);
        }
        r.note("a", false);
        r.note("a", false);
        r.note("a", true);
        r.note("a", false);
        r.note("a", false);
        assert!(!r.resting("a") && r.tasks.len() == 3, "only failures in a row count");
        r.note("a", false);
        assert!(r.resting("a") && !r.resting("b"));
        assert_eq!(r.tasks, [Task::List("b".into(), MediaType::Tv, 1)]);
        r.note("a", true);
        assert!(!r.resting("a"));
    }
}
