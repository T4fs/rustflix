//! What Rustflix knows about titles: every card it has shown, and what the pages of the titles say about them.
//!
//! No source can be asked for "finished romance series from spring 2020 with a dub", and each would answer differently. So
//! the filters and the suggestions work on this memory instead. They answer at once, across all sources, and know more the
//! longer Rustflix is used. See `learn.rs` for how it grows.

use crate::{
    db::{Db, now},
    error::Result,
    providers::{AudioKind, Card, MediaType},
};
use rusqlite::{OptionalExtension, params, types::ToSql};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS titles (
    source_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    card_json TEXT NOT NULL,
    name TEXT NOT NULL,
    media_type TEXT NOT NULL,
    year INTEGER,
    rating REAL,
    genres TEXT NOT NULL DEFAULT '',
    season TEXT,
    status TEXT,
    format TEXT,
    episodes INTEGER,
    audio TEXT NOT NULL DEFAULT '',
    place INTEGER,
    first_seen INTEGER NOT NULL,
    seen_at INTEGER NOT NULL,
    read_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (source_id, item_id)
);
CREATE INDEX IF NOT EXISTS titles_kind ON titles(media_type, seen_at DESC);
";

pub const PAGE: usize = 48;

/// Words in lower case with single spaces, to compare and search names whatever their punctuation.
pub fn plain(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(str::to_lowercase).collect::<Vec<_>>().join(" ")
}

/// "8.6", "7.9/10" and "86%" on one scale from 0 to 10.
pub fn rating(text: &str) -> Option<f64> {
    let digits: String = text.trim().chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let n: f64 = digits.trim_end_matches('.').parse().ok()?;
    let n = if n > 10.0 { n / 10.0 } else { n };
    (n > 0.0 && n <= 10.0).then_some(n)
}

/// One name for each genre, whatever a site calls it.
pub fn genre(name: &str) -> String {
    let g = name.trim().to_lowercase().replace('|', " ");
    match g.as_str() {
        "science fiction" | "sci fi" | "scifi" | "sci-fi & fantasy" => "sci-fi".into(),
        "action & adventure" => "action".into(),
        "romantic" => "romance".into(),
        "comedies" => "comedy".into(),
        "kids & family" => "family".into(),
        "documentaries" => "documentary".into(),
        _ => g,
    }
}

/// "slice of life" as it is written on a button.
pub fn label(genre: &str) -> String {
    let small = ["of", "and", "the", "in"];
    let word = |(i, w): (usize, &str)| {
        if i > 0 && small.contains(&w) {
            return w.to_string();
        }
        let mut up = true;
        w.chars()
            .map(|c| {
                let out = if up { c.to_uppercase().to_string() } else { c.to_string() };
                up = c == '-';
                out
            })
            .collect()
    };
    genre.split(' ').enumerate().map(word).collect::<Vec<String>>().join(" ")
}

fn joined<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    let all: Vec<&str> = items.into_iter().filter(|s| !s.is_empty()).collect();
    if all.is_empty() { String::new() } else { format!("|{}|", all.join("|")) }
}

fn audio_name(a: AudioKind) -> &'static str {
    match a {
        AudioKind::Dub => "dub",
        AudioKind::Sub => "sub",
    }
}

/// Where a card was read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Origin {
    /// On the page of the title, which knows best.
    OwnPage,
    /// In the list of its kind, with so many titles before the first one.
    List(usize),
    /// On the home page, in a search or beside another title.
    Elsewhere,
}

/// Adds what a newer card says to an older one. A list knows less than the page of the title, and must not wipe that out.
fn merged(old: Option<Card>, new: &Card, origin: Origin) -> Card {
    let Some(mut c) = old else { return new.clone() };
    let own_page = origin == Origin::OwnPage;
    if !own_page || c.title.is_empty() {
        c.title.clone_from(&new.title);
    }
    c.poster = new.poster.clone().or(c.poster);
    c.backdrop = new.backdrop.clone().or(c.backdrop);
    c.year = new.year.or(c.year);
    c.badge = new.badge.clone().or(c.badge);
    c.rating = new.rating.clone().or(c.rating);
    c.synopsis = new.synopsis.clone().or(c.synopsis);
    c.source_name.clone_from(&new.source_name);
    if own_page || c.media_type == MediaType::default() {
        c.media_type = new.media_type;
    }
    if !new.genres.is_empty() && (own_page || c.genres.is_empty()) {
        c.genres.clone_from(&new.genres);
    }
    c.facts.update(&new.facts);
    c
}

/// What the filters ask for. Empty means no wish.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub r#type: Option<MediaType>,
    /// Words in the name.
    pub q: String,
    /// Separated by commas; all of them have to fit.
    pub genre: String,
    pub season: String,
    /// "2020", "2010s" or "older" (before 1980).
    pub year: String,
    pub status: String,
    pub format: String,
    pub language: String,
    /// At least this many points out of ten.
    pub rating: Option<f64>,
    /// "13-26", or "101-" for more than a hundred.
    pub episodes: String,
    pub source: String,
    pub sort: String,
    /// "watched", "list" or both.
    pub hide: String,
    /// How many pages, counted from the first, so that a list that is being looked at can be asked for as a whole.
    pub pages: Option<usize>,
}

impl Filter {
    /// Whether anything is asked for that often stands only on the page of a title.
    pub fn needs_pages(&self) -> bool {
        [&self.genre, &self.season, &self.year, &self.status, &self.format, &self.language, &self.episodes].iter().any(|s| !s.is_empty()) || self.rating.is_some()
    }

    /// The wishes as conditions for the database. `maybe` also lets those titles through of which too little is known to tell.
    fn conditions(&self, maybe: bool) -> (String, Vec<Box<dyn ToSql>>) {
        let mut wheres: Vec<String> = vec!["1".into()];
        let mut values: Vec<Box<dyn ToSql>> = Vec::new();
        let mut add = |unknown: &str, fits: &str, value: Box<dyn ToSql>| {
            values.push(value);
            let fits = fits.replace('?', &format!("?{}", values.len()));
            wheres.push(if maybe && !unknown.is_empty() { format!("({unknown} OR {fits})") } else { fits });
        };
        if let Some(t) = self.r#type {
            add("", "media_type = ?", Box::new(t.as_str().to_string()));
        }
        for word in plain(&self.q).split(' ').filter(|w| !w.is_empty()) {
            add("", "instr(name, ?) > 0", Box::new(word.to_string()));
        }
        for g in self.genre.split(',').map(genre).filter(|g| !g.is_empty()) {
            add("genres = ''", "instr(genres, ?) > 0", Box::new(format!("|{g}|")));
        }
        for (column, wish) in [("season", &self.season), ("status", &self.status), ("format", &self.format)] {
            if !wish.is_empty() {
                add(&format!("{column} IS NULL"), &format!("{column} = ?"), Box::new(wish.clone()));
            }
        }
        if let Some(decade) = self.year.strip_suffix("0s").and_then(|d| d.parse::<i32>().ok()) {
            add("year IS NULL", "year / 10 = ?", Box::new(decade));
        } else if self.year == "older" {
            add("year IS NULL", "year < ?", Box::new(1980));
        } else if let Ok(year) = self.year.parse::<i32>() {
            add("year IS NULL", "year = ?", Box::new(year));
        }
        if !self.language.is_empty() {
            add("audio = ''", "instr(audio, ?) > 0", Box::new(format!("|{}|", self.language)));
        }
        if let Some(r) = self.rating {
            add("rating IS NULL", "rating >= ?", Box::new(r));
        }
        if let Some((from, to)) = self.episodes.split_once('-') {
            add("episodes IS NULL", "episodes >= ?", Box::new(from.parse::<i64>().unwrap_or(0)));
            if let Ok(to) = to.parse::<i64>() {
                add("episodes IS NULL", "episodes <= ?", Box::new(to));
            }
        }
        if !self.source.is_empty() {
            add("", "source_id = ?", Box::new(self.source.clone()));
        }
        (wheres.join(" AND "), values)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Found {
    pub items: Vec<Card>,
    pub total: usize,
    pub has_more: bool,
}

/// A choice in one of the filters and how many titles it leads to.
pub type Choice = (String, String, usize);

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Choices {
    pub genres: Vec<Choice>,
    pub seasons: Vec<Choice>,
    pub years: Vec<Choice>,
    pub statuses: Vec<Choice>,
    pub formats: Vec<Choice>,
    pub languages: Vec<Choice>,
    /// Titles of this kind, and of how many the own page has been read.
    pub known: usize,
    pub read: usize,
}

/// A title as the suggestions see it.
#[derive(Debug, Clone)]
pub struct Known {
    pub card: Card,
    pub name: String,
    pub genres: Vec<String>,
    pub rating: Option<f64>,
}

impl Db {
    /// Remembers cards that came from a source.
    pub fn note_titles(&self, cards: &[Card], origin: Origin) -> Result<()> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        {
            let mut read = tx.prepare_cached("SELECT card_json FROM titles WHERE source_id = ?1 AND item_id = ?2")?;
            let mut write = tx.prepare_cached(
                "INSERT INTO titles (source_id, item_id, card_json, name, media_type, year, rating, genres, season, status, format, episodes, audio,
                                     first_seen, seen_at, read_at, place)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14, ?15, ?16)
                 ON CONFLICT(source_id, item_id) DO UPDATE SET card_json = excluded.card_json, name = excluded.name, media_type = excluded.media_type,
                   year = excluded.year, rating = excluded.rating, genres = excluded.genres, season = excluded.season, status = excluded.status,
                   format = excluded.format, episodes = excluded.episodes, audio = excluded.audio, seen_at = excluded.seen_at,
                   read_at = CASE WHEN excluded.read_at > 0 THEN excluded.read_at ELSE read_at END, place = COALESCE(excluded.place, place)",
            )?;
            let at = now();
            if let (Origin::List(from), Some(first)) = (origin, cards.first()) {
                // Whatever stood here the last time has moved on.
                tx.execute(
                    "UPDATE titles SET place = NULL WHERE source_id = ?1 AND media_type = ?2 AND place >= ?3 AND place < ?4",
                    params![first.source_id, first.media_type.as_str(), from as i64, (from + cards.len()) as i64],
                )?;
            }
            for (i, c) in cards.iter().enumerate().filter(|(_, c)| !c.title.is_empty() && !c.source_id.is_empty() && !c.id.is_empty()) {
                let old: Option<String> = read.query_row(params![c.source_id, c.id], |r| r.get(0)).optional()?;
                let c = merged(old.and_then(|j| serde_json::from_str(&j).ok()), c, origin);
                let genres: Vec<String> = c.genres.iter().map(|g| genre(g)).collect();
                write.execute(params![
                    c.source_id,
                    c.id,
                    serde_json::to_string(&c)?,
                    plain(&c.title),
                    c.media_type.as_str(),
                    c.year,
                    c.rating.as_deref().and_then(rating),
                    joined(genres.iter().map(String::as_str)),
                    c.facts.season,
                    c.facts.status,
                    c.facts.format,
                    c.facts.episodes,
                    joined(c.facts.audio.iter().map(|a| audio_name(*a))),
                    at,
                    if origin == Origin::OwnPage { at } else { 0 },
                    if let Origin::List(from) = origin { Some((from + i) as i64) } else { None },
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Languages found while looking for the streams of a title.
    pub fn note_audio(&self, source: &str, item: &str, audio: &[AudioKind]) -> Result<()> {
        if audio.is_empty() {
            return Ok(());
        }
        let json: Option<String> =
            self.lock().query_row("SELECT card_json FROM titles WHERE source_id = ?1 AND item_id = ?2", params![source, item], |r| r.get(0)).optional()?;
        let Some(mut card) = json.and_then(|j| serde_json::from_str::<Card>(&j).ok()) else { return Ok(()) };
        card.facts.audio = audio.to_vec();
        self.note_titles(&[card], Origin::Elsewhere)
    }

    /// The page of a title could not be read; it gets its next chance in a day. If it was never read, the time of the failure
    /// stands there as a negative number until then.
    pub fn title_unreadable(&self, source: &str, item: &str) -> Result<()> {
        let sql = "UPDATE titles SET read_at = CASE WHEN read_at > 0 THEN ?4 ELSE ?3 END WHERE source_id = ?1 AND item_id = ?2";
        self.lock().execute(sql, params![source, item, -now(), now() - 6 * 86400])?;
        Ok(())
    }

    pub fn forget_titles(&self, source: &str) -> Result<()> {
        self.lock().execute("DELETE FROM titles WHERE source_id = ?1", [source])?;
        Ok(())
    }

    /// Titles whose own page has not been read, or not for a week while they are still airing. Watched and listed ones
    /// first, because the suggestions need those most, then what was seen last.
    pub fn titles_to_read(&self, sources: &[String], limit: usize) -> Result<Vec<(String, String)>> {
        if sources.is_empty() {
            return Ok(Vec::new());
        }
        let marks = vec!["?"; sources.len()].join(",");
        let db = self.lock();
        let mut st = db.prepare(&format!(
            "SELECT t.source_id, t.item_id,
                    EXISTS(SELECT 1 FROM watch_progress w WHERE w.source_id = t.source_id AND w.item_id = t.item_id)
                    OR EXISTS(SELECT 1 FROM my_list l WHERE l.source_id = t.source_id AND l.item_id = t.item_id) AS mine
             FROM titles t
             WHERE t.source_id IN ({marks})
               AND (t.read_at = 0 OR (t.read_at < 0 AND t.read_at > {}) OR (t.read_at BETWEEN 1 AND {} AND (t.status IS NULL OR t.status <> 'finished') AND t.media_type <> 'movie'))
             ORDER BY mine DESC, t.read_at = 0 DESC, t.seen_at DESC, t.rowid DESC LIMIT {limit}",
            86400 - now(),
            now() - 7 * 86400
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(sources), |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Up to `limit` titles that may fit but whose own page has not been read yet, those at the top of the lists first, and how
    /// many there are in all.
    pub fn unread_titles(&self, sources: &[String], f: &Filter, limit: usize) -> Result<(Vec<(String, String)>, usize)> {
        if sources.is_empty() {
            return Ok((Vec::new(), 0));
        }
        let (wishes, mut values) = f.conditions(true);
        let marks: Vec<String> = (1..=sources.len()).map(|i| format!("?{}", values.len() + i)).collect();
        values.extend(sources.iter().map(|s| Box::new(s.clone()) as Box<dyn ToSql>));
        let from = format!("FROM titles WHERE read_at = 0 AND source_id IN ({}) AND {wishes}", marks.join(","));
        let db = self.lock();
        let count: i64 = db.query_row(&format!("SELECT COUNT(*) {from}"), rusqlite::params_from_iter(values.iter()), |r| r.get(0))?;
        if limit == 0 || count == 0 {
            return Ok((Vec::new(), count as usize));
        }
        let mut st = db.prepare(&format!("SELECT source_id, item_id {from} ORDER BY place IS NULL, place, rowid LIMIT {limit}"))?;
        let rows = st.query_map(rusqlite::params_from_iter(values.iter()), |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok((rows, count as usize))
    }

    /// Everything the suggestions may choose from, what was seen last first.
    pub fn known_titles(&self, sources: &[String]) -> Result<Vec<Known>> {
        let db = self.lock();
        let mut st = db.prepare("SELECT source_id, card_json, name, genres, rating FROM titles ORDER BY seen_at DESC LIMIT 6000")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<f64>>(4)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (source, json, name, genres, rating) = row?;
            if !sources.contains(&source) {
                continue;
            }
            let Ok(card) = serde_json::from_str(&json) else { continue };
            out.push(Known { card, name, genres: genres.split('|').filter(|g| !g.is_empty()).map(str::to_string).collect(), rating });
        }
        Ok(out)
    }

    /// Titles that fit every wish. A title that several sources have appears once.
    pub fn find_titles(&self, f: &Filter, sources: &[String], profile: i64) -> Result<Found> {
        let order = match f.sort.as_str() {
            "title" => "name",
            "year" => "year IS NULL, year DESC, rating DESC",
            "rating" => "rating IS NULL, rating DESC, year DESC",
            "new" => "first_seen DESC, seen_at DESC",
            // As the sources list them, taking turns.
            _ => "place IS NULL, place, seen_at DESC",
        };
        let (filter, values) = f.conditions(false);
        let db = self.lock();
        let mut hidden: HashSet<String> = HashSet::new();
        for (what, table) in [("watched", "watch_progress"), ("list", "my_list")] {
            if f.hide.contains(what) {
                let mut st = db.prepare(&format!("SELECT DISTINCT title FROM {table} WHERE profile_id = ?1"))?;
                for title in st.query_map([profile], |r| r.get::<_, String>(0))? {
                    hidden.insert(plain(&title?));
                }
            }
        }
        let mut st = db.prepare(&format!("SELECT rowid, source_id, name, media_type FROM titles WHERE {filter} ORDER BY {order}, rowid"))?;
        let rows = st.query_map(rusqlite::params_from_iter(values.iter()), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        for row in rows {
            let (id, source, name, kind) = row?;
            if sources.contains(&source) && !hidden.contains(&name) && seen.insert((name, kind)) {
                ids.push(id);
            }
        }
        let most = f.pages.unwrap_or(1).clamp(1, 40) * PAGE;
        let mut read = db.prepare("SELECT card_json FROM titles WHERE rowid = ?1")?;
        let mut items = Vec::new();
        for id in ids.iter().take(most) {
            let json: String = read.query_row([id], |r| r.get(0))?;
            items.extend(serde_json::from_str(&json).ok());
        }
        Ok(Found { items, total: ids.len(), has_more: ids.len() > most })
    }

    /// What can be chosen in the filters for one kind of title, or for all of them.
    pub fn title_choices(&self, kind: Option<MediaType>, sources: &[String]) -> Result<Choices> {
        let db = self.lock();
        let mut st = db.prepare("SELECT source_id, genres, year, season, status, format, audio, read_at FROM titles WHERE ?1 = '' OR media_type = ?1")?;
        let kind = kind.map_or("", MediaType::as_str);
        let mut out = Choices::default();
        let (mut genres, mut years) = (HashMap::<String, usize>::new(), BTreeMap::<i32, usize>::new());
        let mut rest: [HashMap<String, usize>; 4] = Default::default();
        let rows = st.query_map([kind], |r| {
            let source: String = r.get(0)?;
            let lists: (String, String) = (r.get(1)?, r.get(6)?);
            let single: [Option<String>; 3] = [r.get(3)?, r.get(4)?, r.get(5)?];
            Ok((source, lists, r.get::<_, Option<i32>>(2)?, single, r.get::<_, i64>(7)?))
        })?;
        for row in rows {
            let (source, (g, audio), year, single, read) = row?;
            if !sources.contains(&source) {
                continue;
            }
            out.known += 1;
            out.read += usize::from(read > 0);
            for g in g.split('|').filter(|g| !g.is_empty()) {
                *genres.entry(g.to_string()).or_default() += 1;
            }
            if let Some(y) = year.filter(|y| (1900..2100).contains(y)) {
                *years.entry(y).or_default() += 1;
            }
            for (i, v) in single.into_iter().enumerate() {
                if let Some(v) = v {
                    *rest[i].entry(v).or_default() += 1;
                }
            }
            for a in audio.split('|').filter(|a| !a.is_empty()) {
                *rest[3].entry(a.to_string()).or_default() += 1;
            }
        }
        // A word that only one page uses is a tag, not a genre.
        let least = if out.known > 60 { 2 } else { 1 };
        out.genres = genres.into_iter().filter(|(_, n)| *n >= least).map(|(g, n)| { let name = label(&g); (g, name, n) }).collect();
        out.genres.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
        out.genres.truncate(48);
        out.years = years_and_decades(&years);
        let named = |map: &HashMap<String, usize>, names: &[(&str, &str)]| -> Vec<Choice> {
            names.iter().filter_map(|(id, name)| Some(((*id).to_string(), (*name).to_string(), *map.get(*id)?))).collect()
        };
        out.seasons = named(&rest[0], &[("winter", "Winter"), ("spring", "Spring"), ("summer", "Summer"), ("fall", "Fall")]);
        out.statuses = named(&rest[1], &[("airing", "Airing"), ("finished", "Finished"), ("upcoming", "Upcoming")]);
        out.formats = named(&rest[2], &[("series", "Series"), ("film", "Film"), ("ova", "OVA"), ("ona", "ONA"), ("special", "Special")]);
        out.languages = named(&rest[3], &[("dub", "Dub"), ("sub", "Sub")]);
        Ok(out)
    }
}

/// The last years one by one, before that whole decades.
fn years_and_decades(years: &BTreeMap<i32, usize>) -> Vec<Choice> {
    let single = years.iter().rev().take(12).map(|(y, n)| (y.to_string(), y.to_string(), *n));
    let mut out: Vec<Choice> = single.collect();
    let mut decades: BTreeMap<i32, usize> = BTreeMap::new();
    let mut older = 0;
    for (y, n) in years {
        if *y < 1980 { older += n } else { *decades.entry(y / 10).or_default() += n }
    }
    if years.len() > 3 {
        out.extend(decades.iter().rev().map(|(d, n)| (format!("{d}0s"), format!("{d}0s"), *n)));
    }
    if older > 0 {
        out.push(("older".into(), "Before 1980".into(), older));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Progress, providers::facts::Facts};

    fn card(source: &str, id: &str, title: &str, year: i32, genres: &[&str]) -> Card {
        Card { id: id.into(), title: title.into(), year: Some(year), genres: genres.iter().map(|g| (*g).to_string()).collect(), media_type: MediaType::Anime,
            source_id: source.into(), source_name: source.to_uppercase(), ..Card::default() }
    }

    fn filled() -> Db {
        let db = Db::open_in_memory().unwrap();
        let facts = |season: &str, status: &str, episodes| Facts { season: Some(season.into()), status: Some(status.into()), episodes: Some(episodes), audio: vec![AudioKind::Dub], ..Facts::default() };
        let mut a = card("s1", "a", "Lantern Street", 2020, &["Romance", "Comedy"]);
        (a.facts, a.rating) = (facts("spring", "finished", 12), Some("8.6".into()));
        let mut b = card("s1", "b", "Salt Harbor", 2021, &["Science Fiction"]);
        (b.facts, b.rating) = (facts("fall", "airing", 30), Some("71%".into()));
        db.note_titles(&[a, b], Origin::OwnPage).unwrap();
        db.note_titles(&[card("s1", "c", "Lantern Road", 1975, &[]), card("s2", "x", "LANTERN  street!", 2020, &["Romance"])], Origin::Elsewhere).unwrap();
        db
    }

    fn names(db: &Db, f: Filter) -> Vec<String> {
        let found = db.find_titles(&f, &["s1".into(), "s2".into()], 1).unwrap();
        assert_eq!(found.total, found.items.len());
        found.items.into_iter().map(|c| c.id).collect()
    }

    #[test]
    fn every_filter_and_their_combination() {
        let db = filled();
        let f = Filter::default();
        assert_eq!(names(&db, Filter { sort: "title".into(), ..f.clone() }), ["c", "a", "b"], "the copy in the other source is folded in");
        assert_eq!(names(&db, Filter { genre: "Romance,Comedy".into(), ..f.clone() }), ["a"]);
        assert_eq!(names(&db, Filter { genre: "sci-fi".into(), ..f.clone() }), ["b"]);
        assert_eq!(names(&db, Filter { season: "spring".into(), year: "2020".into(), ..f.clone() }), ["a"]);
        assert_eq!(names(&db, Filter { year: "2020s".into(), sort: "year".into(), ..f.clone() }), ["b", "a"]);
        assert_eq!(names(&db, Filter { year: "older".into(), ..f.clone() }), ["c"]);
        assert_eq!(names(&db, Filter { status: "airing".into(), language: "dub".into(), ..f.clone() }), ["b"]);
        assert_eq!(names(&db, Filter { rating: Some(8.0), ..f.clone() }), ["a"]);
        assert_eq!(names(&db, Filter { episodes: "13-".into(), ..f.clone() }), ["b"]);
        assert_eq!(names(&db, Filter { episodes: "1-12".into(), ..f.clone() }), ["a"]);
        assert_eq!(names(&db, Filter { q: "lantern".into(), sort: "rating".into(), ..f.clone() }), ["a", "c"]);
        assert_eq!(names(&db, Filter { source: "s2".into(), ..f.clone() }), ["x"]);
        assert!(names(&db, Filter { r#type: Some(MediaType::Movie), ..f.clone() }).is_empty());
        let p = Progress { source_id: "s1".into(), item_id: "a".into(), episode_id: "1".into(), episode_label: None, title: "Lantern Street".into(), poster_url: None,
            media_type: "anime".into(), position_secs: 9.0, duration_secs: 10.0, completed: true, updated_at: 0, next: None };
        db.save_progress(1, &p).unwrap();
        assert_eq!(names(&db, Filter { hide: "watched".into(), sort: "title".into(), ..f }), ["c", "b"]);
    }

    #[test]
    fn titles_that_may_fit_are_read_first() {
        let db = Db::open_in_memory().unwrap();
        let ids = ["s1".to_string()];
        let list: Vec<Card> = ["d", "e", "f"].iter().map(|id| card("s1", id, &format!("Title {id}"), 2020, if *id == "e" { &["Horror"] } else { &[] })).collect();
        db.note_titles(&list, Origin::List(48)).unwrap();
        db.note_titles(&[card("s1", "g", "Title g", 2019, &[])], Origin::List(0)).unwrap();
        let wish = Filter { genre: "romance".into(), season: "spring".into(), ..Filter::default() };
        let (first, all) = db.unread_titles(&ids, &wish, 2).unwrap();
        assert_eq!((first, all), (vec![("s1".into(), "g".into()), ("s1".into(), "d".into())], 3), "the top of the list, and nothing that cannot fit");
        assert_eq!(db.unread_titles(&ids, &Filter { year: "2020".into(), ..wish.clone() }, 0).unwrap(), (vec![], 2));
        let facts = Facts { season: Some("spring".into()), ..Facts::default() };
        db.note_titles(&[Card { facts, ..card("s1", "d", "Title d", 2020, &["Romance"]) }], Origin::OwnPage).unwrap();
        assert_eq!(db.unread_titles(&ids, &wish, 0).unwrap().1, 2);
        assert_eq!(names(&db, wish.clone()), ["d"]);
        // The order of the lists, also after they have changed.
        assert_eq!(names(&db, Filter::default()), ["g", "d", "e", "f"]);
        db.note_titles(&[card("s1", "f", "Title f", 2020, &[]), card("s1", "g", "Title g", 2019, &[])], Origin::List(0)).unwrap();
        assert_eq!(names(&db, Filter::default()), ["f", "g", "d", "e"]);
        assert!(wish.needs_pages() && !Filter { q: "x".into(), sort: "title".into(), ..Filter::default() }.needs_pages());
    }

    #[test]
    fn choices_count_what_is_there() {
        let db = filled();
        let c = db.title_choices(Some(MediaType::Anime), &["s1".into()]).unwrap();
        assert_eq!((c.known, c.read), (3, 2));
        assert_eq!(c.genres.iter().map(|g| (g.1.as_str(), g.2)).collect::<Vec<_>>(), [("Comedy", 1), ("Romance", 1), ("Sci-Fi", 1)]);
        assert_eq!(c.seasons.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["spring", "fall"]);
        assert_eq!((c.languages[0].0.as_str(), c.languages[0].2), ("dub", 2));
        assert!(c.years.iter().any(|y| y.0 == "older"));
    }

    #[test]
    fn a_list_does_not_wipe_out_what_the_page_said() {
        let db = filled();
        db.note_titles(&[Card { genres: vec![], rating: None, year: None, badge: Some("EP 12".into()), ..card("s1", "a", "Lantern Street", 0, &[]) }], Origin::Elsewhere).unwrap();
        let found = db.find_titles(&Filter { genre: "comedy".into(), status: "finished".into(), ..Filter::default() }, &["s1".into()], 1).unwrap();
        let c = &found.items[0];
        assert_eq!((c.year, c.rating.as_deref(), c.badge.as_deref()), (Some(2020), Some("8.6"), Some("EP 12")));
        assert_eq!(db.titles_to_read(&["s1".into(), "s2".into()], 9).unwrap().len(), 2, "only those known from lists");
        db.title_unreadable("s1", "c").unwrap();
        assert_eq!(db.titles_to_read(&["s1".into()], 9).unwrap(), []);
        db.lock().execute("UPDATE titles SET read_at = read_at + 90000 WHERE item_id = 'c'", []).unwrap();
        assert_eq!(db.titles_to_read(&["s1".into()], 9).unwrap(), [("s1".to_string(), "c".to_string())], "its next chance, a day later");
        db.forget_titles("s1").unwrap();
        assert_eq!(db.known_titles(&["s1".into(), "s2".into()]).unwrap().len(), 1);
    }

    #[test]
    fn names_ratings_and_genres() {
        assert_eq!(plain("  Kaguya-sama: Love is War? "), "kaguya sama love is war");
        assert_eq!((rating("★ 8.6"), rating("86%"), rating("N/A"), rating("7/10")), (Some(8.6), Some(8.6), None, Some(7.0)));
        assert_eq!((genre("Science Fiction"), label("slice of life"), label("sci-fi")), ("sci-fi".into(), "Slice of Life".into(), "Sci-Fi".into()));
    }
}
