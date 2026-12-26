//! Which titles of a source are seasons of the same series.
//!
//! Many sites list every season, OVA and film as a title of its own, and only the names show that they belong
//! together: "Show", "Show Season 2", "Show: The Movie". Nothing in here knows any particular site.

use super::{Card, MediaType, rules::squeeze};
use regex::Regex;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

const MAX_ENTRIES: usize = 24;

/// One card of the season selector.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeasonEntry {
    pub item_id: String,
    /// Short name within the series: "Season 2", "OVA", "The Movie".
    pub label: String,
    pub title: String,
    pub poster: Option<String>,
    pub year: Option<i32>,
    pub current: bool,
}

macro_rules! pattern {
    ($name:ident, $re:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).expect("valid pattern"));
    };
}

pattern!(BRACKETS, r"\([^)]*\)|\[[^\]]*\]");
// Where a name stops being the name of the series.
pattern!(
    MARKER,
    r"(?i)\b(?:(?:the\s+)?final\s+season|season\s*\d{1,2}|\d{1,2}(?:st|nd|rd|th)\s+season|(?:second|third|fourth|fifth|sixth)\s+season|s\d{1,2}|(?:part|cour)\s*(?:\d{1,2}|[ivx]{1,4}|one|two|three)|o[vn]as?|oads?|specials?|(?:the\s+)?movie|film|tv)\b"
);
pattern!(SUBTITLE, r":\s+|\s+[-–—~〜]");
pattern!(LAST_NUMBER, r"(?i)\s+(?:ii|iii|iv|v|vi|vii|viii|ix|x|\d{1,2})\W*$");
pattern!(FIRST_NUMBER, r"(?i)^\W*(ii|iii|iv|v|vi|vii|viii|ix|x|\d{1,2})\b");
pattern!(SEASON, r"(?i)\bseason\s*(\d{1,2})\b|\b(\d{1,2})(?:st|nd|rd|th)\s+season\b|\b(second|third|fourth|fifth|sixth)\s+season\b|\bs(\d{1,2})\b");
pattern!(FINAL, r"(?i)\bfinal\s+season\b");
pattern!(PART, r"(?i)\b(?:part|cour)\s*(\d{1,2}|[ivx]{1,4}|one|two|three)\b");
pattern!(SIDE, r"(?i)\b(ova|oad|ona|special)s?\b");
pattern!(FILM, r"(?i)\b(?:the\s+)?(?:movie|film)\b");

fn letters(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Lower-case words, each with the position where it ends.
fn words(s: &str) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut open = false;
    for (i, c) in s.char_indices() {
        if c.is_alphanumeric() {
            if !open {
                out.push((String::new(), i));
            }
            if let Some(last) = out.last_mut() {
                last.0.extend(c.to_lowercase());
                last.1 = i + c.len_utf8();
            }
        }
        open = c.is_alphanumeric();
    }
    out
}

fn number(s: &str) -> u32 {
    let lower = s.to_lowercase();
    let names = [
        ("one", 1), ("two", 2), ("three", 3), ("second", 2), ("third", 3), ("fourth", 4), ("fifth", 5), ("sixth", 6), ("i", 1),
        ("ii", 2), ("iii", 3), ("iv", 4), ("v", 5), ("vi", 6), ("vii", 7), ("viii", 8), ("ix", 9), ("x", 10),
    ];
    lower.parse().ok().or_else(|| names.iter().find(|(n, _)| *n == lower).map(|(_, v)| *v)).unwrap_or(0)
}

/// The name all parts of a series share, guessed from one of them. Good for searching the rest.
pub fn series_name(title: &str) -> String {
    let mut name = squeeze(&BRACKETS.replace_all(title, " "));
    if let Some(m) = MARKER.find(&name).filter(|m| letters(&name[..m.start()]) >= 3) {
        name.truncate(m.start());
    }
    if let Some(m) = SUBTITLE.find(&name) {
        let left = &name[..m.start()];
        if letters(left) >= 5 || words(left).len() > 1 {
            name.truncate(m.start());
        }
    }
    if let Some(m) = LAST_NUMBER.find(&name).filter(|m| letters(&name[..m.start()]) >= 3) {
        name.truncate(m.start());
    }
    let short = name.trim().trim_end_matches([':', '-', '–', '—', '~', ',']).trim().to_string();
    if short.is_empty() { squeeze(title) } else { short }
}

/// Whether what follows the name of the series makes this another part of it, and not a different title that
/// starts with the same words.
fn continues(rest: &str, name_words: usize) -> bool {
    let Some(first) = rest.chars().next() else { return true };
    if !first.is_whitespace() {
        // "Spider-Man" is no season of "Spider", and "Charlotte's Web" none of "Charlotte".
        let glued = matches!(first, '\'' | '’' | '-' | '&' | '/') && rest.chars().nth(1).is_some_and(char::is_alphanumeric);
        return !glued;
    }
    let tail = rest.trim_start();
    let next = tail.chars().next();
    next.is_none_or(|c| !c.is_alphanumeric() && !matches!(c, '&' | '+'))
        || name_words >= 3
        || FIRST_NUMBER.is_match(tail)
        || MARKER.find(tail).is_some_and(|m| m.start() == 0)
}

fn belongs(title: &str, name: &[String]) -> bool {
    let w = words(title);
    w.len() >= name.len()
        && w.iter().zip(name).all(|((a, _), b)| a == b)
        && continues(&title[w[name.len() - 1].1..], name.len())
}

fn tidy(s: &str) -> String {
    squeeze(s).trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '!' | '?')).trim().chars().take(40).collect()
}

/// `(place in the series, label)` for the part of a title that follows the shared name. No label means an
/// unnumbered season, usually the first.
fn describe(rest: &str, kind: MediaType) -> (u32, Option<String>) {
    let part = PART.captures(rest).map(|c| number(&c[1]));
    let with_part = |label: String| part.map_or(label.clone(), |p| format!("{label} Part {p}"));
    let film = kind == MediaType::Movie || FILM.is_match(rest);
    if FINAL.is_match(rest) {
        return (900 + part.unwrap_or(0), Some(with_part("Final Season".into())));
    }
    if !film {
        let season = SEASON.captures(rest).or_else(|| FIRST_NUMBER.captures(rest));
        if let Some(n) = season.and_then(|c| c.iter().skip(1).flatten().next().map(|m| number(m.as_str()))).filter(|n| *n > 0) {
            return (n * 10 + part.unwrap_or(0), Some(with_part(format!("Season {n}"))));
        }
    }
    if let Some(c) = SIDE.captures(rest) {
        let label = if c[1].eq_ignore_ascii_case("special") { "Special".into() } else { c[1].to_uppercase() };
        return (2000, Some(label));
    }
    if film {
        let own = tidy(&FILM.replace_all(rest, " "));
        return (3000, Some(if letters(&own) >= 3 { own } else { "The Movie".into() }));
    }
    if let Some(p) = part {
        return (10 + p, Some(format!("Part {p}")));
    }
    let own = tidy(rest);
    if letters(&own) == 0 { (10, None) } else { (1000, Some(own)) }
}

/// The parts of the series `current` belongs to, in order, picked from what a search for its name returned.
/// Empty when there is nothing to choose from.
pub fn seasons(current: &Card, found: &[Card]) -> Vec<SeasonEntry> {
    let name: Vec<String> = words(&series_name(&current.title)).into_iter().map(|(w, _)| w).collect();
    if name.is_empty() {
        return Vec::new();
    }
    // The list often has a smaller picture than the title page. Its year also comes first: the other parts are only known
    // from there, and years are compared below.
    let twin = found.iter().find(|c| c.id == current.id);
    let mut here = current.clone();
    here.year = twin.and_then(|t| t.year).or(here.year);
    here.poster = twin.and_then(|t| t.poster.clone()).or(here.poster);

    let mut ids = HashSet::from([here.id.clone()]);
    let same = |c: &Card| (words(&c.title).into_iter().map(|(w, _)| w).collect::<Vec<_>>(), c.title.contains('?'), c.year);
    let mut names = HashSet::from([same(&here)]);
    let mut group = vec![here];
    for c in found {
        // The same title twice under two ids is a copy, not another season.
        if belongs(&c.title, &name) && ids.insert(c.id.clone()) && names.insert(same(c)) {
            group.push(c.clone());
        }
    }
    if group.len() < 2 || group.iter().all(|c| c.media_type == MediaType::Movie) {
        return Vec::new();
    }

    // Often all parts share more than the name that was searched: "Show: Its Long Subtitle". What tells seasons
    // apart must stay out of it.
    let split: Vec<Vec<(String, usize)>> = group.iter().map(|c| words(&c.title)).collect();
    let limit = |i: usize| {
        let cut = MARKER.find(&group[i].title).map_or(usize::MAX, |m| m.start());
        split[i].iter().take_while(|(_, end)| *end <= cut).count()
    };
    let most = (0..group.len()).map(limit).min().unwrap_or(0);
    let shared = (0..most).take_while(|k| split.iter().all(|w| w[*k].0 == split[0][*k].0)).count();

    let dated = group.iter().all(|c| c.year.is_some());
    let mut parts: Vec<(i32, u32, Option<String>, &Card, bool)> = group
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let from = if shared == 0 { 0 } else { split[i][shared - 1].1 };
            let (place, label) = describe(&c.title[from..], c.media_type);
            // With a year missing somewhere, the numbers alone decide.
            (if dated { c.year.unwrap_or(0) } else { 0 }, place, label, c, i == 0)
        })
        .collect();
    parts.sort_by_key(|p| (p.0, p.1));

    let mut used: HashSet<String> = parts.iter().filter_map(|p| p.2.clone()).collect();
    let mut next = 1;
    for p in &mut parts {
        if p.2.is_none() {
            while used.contains(&format!("Season {next}")) {
                next += 1;
            }
            let label = format!("Season {next}");
            used.insert(label.clone());
            p.2 = Some(label);
        }
    }
    let mut times: HashMap<String, u32> = HashMap::new();
    for p in &parts {
        *times.entry(p.2.clone().unwrap_or_default()).or_default() += 1;
    }
    let mut count: HashMap<String, u32> = HashMap::new();
    let mut out: Vec<SeasonEntry> = parts
        .into_iter()
        .map(|(_, _, label, c, current)| {
            let mut label = label.unwrap_or_default();
            if times[&label] > 1 {
                let n = count.entry(label.clone()).or_default();
                *n += 1;
                if *n > 1 {
                    label = format!("{label} {n}");
                }
            }
            SeasonEntry { item_id: c.id.clone(), label, title: c.title.clone(), poster: c.poster.clone(), year: c.year, current }
        })
        .collect();
    if out.len() > MAX_ENTRIES {
        let at = out.iter().position(|e| e.current).unwrap_or(0);
        let from = at.saturating_sub(MAX_ENTRIES / 2).min(out.len() - MAX_ENTRIES);
        out = out.drain(from..from + MAX_ENTRIES).collect();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(title: &str, year: i32, kind: MediaType) -> Card {
        Card { id: format!("/{title}"), title: title.into(), year: (year > 0).then_some(year), media_type: kind, ..Card::default() }
    }

    fn labels(titles: &[(&str, i32, MediaType)], open: usize) -> Vec<String> {
        let cards: Vec<Card> = titles.iter().map(|(t, y, k)| card(t, *y, *k)).collect();
        let list = seasons(&cards[open], &cards);
        assert!(list.is_empty() || list.iter().filter(|e| e.current).map(|e| &e.title).eq([&cards[open].title]));
        list.into_iter().map(|e| e.label).collect()
    }

    #[test]
    fn names_of_series() {
        for (title, name) in [
            ("Star Harbor", "Star Harbor"),
            ("Star Harbor Season 3 Part 2", "Star Harbor"),
            ("Star Harbor 2nd Season", "Star Harbor"),
            ("Star Harbor IV", "Star Harbor"),
            ("Star Harbor (2021)", "Star Harbor"),
            ("Star Harbor: The Salt Arc", "Star Harbor"),
            ("STAR HARBOR THE MOVIE -NIGHT FERRY-", "STAR HARBOR"),
            ("Re:TURN -Another Life at Sea- Season 2", "Re:TURN"),
            ("Mind Meter 100 II", "Mind Meter 100"),
            ("Harbor!! 3rd Season", "Harbor!!"),
            ("K: Missing", "K: Missing"),
            ("Special A", "Special A"),
            ("Movie", "Movie"),
        ] {
            assert_eq!(series_name(title), name, "{title}");
        }
    }

    #[test]
    fn numbered_seasons_ova_and_film() {
        use MediaType::{Movie, Tv};
        let titles = [
            ("Star Harbor Season 3", 2022, Tv),
            ("Star Harbor: The Movie", 2023, Movie),
            ("Star Harbor", 2019, Tv),
            ("Star Harbor OVA", 2020, Tv),
            ("Star Harbor Season 2", 2021, Tv),
            ("Starlight Harbor", 2020, Tv),
            ("Star Harbors of the World", 2018, Tv),
        ];
        let expected = ["Season 1", "OVA", "Season 2", "Season 3", "The Movie"];
        // The same row, whichever part is open.
        for open in 0..5 {
            assert_eq!(labels(&titles, open), expected, "{}", titles[open].0);
        }
        assert!(labels(&titles, 5).is_empty());
    }

    #[test]
    fn shared_subtitles_arcs_and_missing_years() {
        use MediaType::{Anime, Movie};
        let titles = [
            ("Salt Hunter: Tales of the Tide Final Season", 0, Anime),
            ("Salt Hunter -Tales of the Tide- The Movie: Endless Night", 0, Movie),
            ("Salt Hunter: Tales of the Tide Lantern District Arc", 0, Anime),
            ("Salt Hunter: Tales of the Tide", 2019, Anime),
            ("Salt Hunter: Tales of the Tide 2nd Season Part 2", 0, Anime),
        ];
        assert_eq!(labels(&titles, 3), ["Season 1", "Season 2 Part 2", "Final Season", "Lantern District Arc", "Endless Night"]);
    }

    #[test]
    fn unnumbered_and_repeated_parts() {
        use MediaType::Tv;
        let titles = [
            ("Queen's Gambit Club: Love Is Chess", 2019, Tv),
            ("Queen's Gambit Club: Love Is Chess?", 2020, Tv),
            ("Queen's Gambit Club: Love Is Chess OVA", 2021, Tv),
            ("Queen's Gambit Club: Love Is Chess OVA (2022)", 2022, Tv),
            ("Queen's Gambit Club: Love Is Chess - Ultra Romantic", 2022, Tv),
        ];
        assert_eq!(labels(&titles, 0), ["Season 1", "Season 2", "OVA", "Ultra Romantic", "OVA 2"]);
        // A copy of the same title adds nothing to choose from.
        let copy = [card("Star Harbor", 2019, Tv), Card { id: "/copy".into(), ..card("Star Harbor", 2019, Tv) }];
        assert!(seasons(&copy[0], &copy).is_empty());
    }

    #[test]
    fn other_titles_with_the_same_first_words_stay_out() {
        use MediaType::{Movie, Tv};
        let titles = [("Monster", 2004, Tv), ("Monster Musicians", 2015, Tv), ("Monster's Inn", 2016, Tv), ("Monster & Me", 2017, Tv), ("Monster II", 2020, Tv)];
        assert_eq!(labels(&titles, 0), ["Season 1", "Season 2"]);
        // Films with sequels are not seasons.
        assert!(labels(&[("Toy Boat", 1995, Movie), ("Toy Boat 2", 1999, Movie)], 0).is_empty());
    }
}
