//! "Suggested for you": guesses what someone would like from what they usually watch.
//!
//! Everything happens on this device, and nobody else learns what is watched. Each finished or listed title is a vote for its
//! genres, its kind, its time and the words of its story. Recent votes count more, and a genre that every other title has says
//! little. The titles that fit best are then picked one by one, each time preferring something that is not just like the ones
//! already chosen.

use crate::{
    db::Progress,
    providers::{Card, MediaType, seasons::series_name},
    titles::{Known, plain},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Someone's opinion about one title: how much of it they watched, and how long ago.
#[derive(Debug, Clone)]
pub struct Vote {
    pub source_id: String,
    pub item_id: String,
    pub title: String,
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    #[serde(flatten)]
    pub card: Card,
    /// How well it fits, 50 to 99.
    pub fit: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Suggestions {
    pub items: Vec<Suggestion>,
    /// Titles like the one watched last, and its name.
    pub because: Option<String>,
    pub similar: Vec<Suggestion>,
}

/// Half of a vote is gone after this many days.
const HALF_LIFE: f64 = 45.0;

/// Votes from what was watched and what stands on My List, one per title, the newest first.
pub fn votes(history: &[Progress], listed: &[(String, String, String)], now: i64) -> Vec<Vote> {
    let mut out: Vec<Vote> = Vec::new();
    let mut at: HashMap<(String, String), usize> = HashMap::new();
    for p in history {
        let share = if p.completed { 1.0 } else if p.duration_secs > 0.0 { (p.position_secs / p.duration_secs).clamp(0.0, 1.0) } else { 0.0 };
        // A few minutes to try something out are no opinion.
        if share < 0.12 && p.position_secs < 480.0 {
            continue;
        }
        let days = (now - p.updated_at).max(0) as f64 / 86_400.0;
        let worth = share.max(0.25) * 0.5_f64.powf(days / HALF_LIFE);
        let key = (p.source_id.clone(), p.item_id.clone());
        match at.get(&key) {
            // More episodes are a stronger vote, but a series with 300 of them must not drown out everything else.
            Some(i) => out[*i].weight = (out[*i].weight + worth * 0.25).min(3.0),
            None => {
                at.insert(key, out.len());
                out.push(Vote { source_id: p.source_id.clone(), item_id: p.item_id.clone(), title: p.title.clone(), weight: worth });
            }
        }
    }
    for (source, item, title) in listed {
        let key = (source.clone(), item.clone());
        match at.get(&key) {
            Some(i) => out[*i].weight += 0.3,
            None => out.push(Vote { source_id: source.clone(), item_id: item.clone(), title: title.clone(), weight: 0.6 }),
        }
    }
    out
}

const COMMON: &[&str] = &[
    "about", "after", "again", "against", "also", "another", "back", "become", "becomes", "been", "before", "being", "between", "both", "come", "comes", "could",
    "down", "each", "even", "ever", "every", "find", "finds", "first", "from", "gets", "goes", "have", "having", "help", "her", "here", "himself", "herself",
    "into", "itself", "just", "know", "known", "like", "long", "made", "make", "makes", "many", "more", "most", "much", "must", "named", "never", "only", "other",
    "over", "people", "season", "series", "show", "soon", "some", "story", "such", "take", "takes", "than", "that", "their", "them", "then", "there", "these", "they",
    "this", "those", "through", "time", "turns", "under", "until", "upon", "very", "want", "wants", "well", "were", "what", "when", "where", "which", "while",
    "will", "with", "without", "would", "year", "years", "your",
];

/// The words of a story that may tell what it is about.
fn story(card: &Card) -> HashSet<String> {
    let text = plain(card.synopsis.as_deref().unwrap_or_default());
    text.split(' ').filter(|w| w.chars().count() > 3 && !COMMON.contains(w)).take(120).map(str::to_string).collect()
}

struct Title<'a> {
    known: &'a Known,
    words: HashSet<String>,
    series: String,
}

/// How rare each genre and word is among all known titles. What nearly everything has is worth next to nothing.
struct Rarity {
    genres: HashMap<String, f64>,
    words: HashMap<String, f64>,
}

impl Rarity {
    fn of(all: &[Title]) -> Self {
        let (mut genres, mut words) = (HashMap::<String, f64>::new(), HashMap::<String, f64>::new());
        for t in all {
            t.known.genres.iter().for_each(|g| *genres.entry(g.clone()).or_default() += 1.0);
            t.words.iter().for_each(|w| *words.entry(w.clone()).or_default() += 1.0);
        }
        let n = all.len().max(1) as f64;
        let worth = |map: HashMap<String, f64>| map.into_iter().map(|(k, count)| (k, (1.0 + n / count).ln())).collect::<HashMap<_, _>>();
        // A word that appears only once connects nothing.
        words.retain(|_, count| *count > 1.0);
        Self { genres: worth(genres), words: worth(words) }
    }
}

/// What someone likes, as sums over their votes.
#[derive(Default)]
struct Taste {
    genres: HashMap<String, f64>,
    words: HashMap<String, f64>,
    kinds: HashMap<MediaType, f64>,
    years: Vec<(i32, f64)>,
    total: f64,
}

impl Taste {
    fn add(&mut self, t: &Title, weight: f64, rarity: &Rarity) {
        let many = (t.known.genres.len().max(1) as f64).sqrt();
        for g in &t.known.genres {
            *self.genres.entry(g.clone()).or_default() += weight * rarity.genres.get(g).copied().unwrap_or(0.0) / many;
        }
        for w in &t.words {
            if let Some(r) = rarity.words.get(w) {
                *self.words.entry(w.clone()).or_default() += weight * r;
            }
        }
        *self.kinds.entry(t.known.card.media_type).or_default() += weight;
        if let Some(y) = t.known.card.year {
            self.years.push((y, weight));
        }
        self.total += weight;
    }

    /// How well a title fits, 0 to 1.
    fn fit(&self, t: &Title, rarity: &Rarity) -> f64 {
        let genres = closeness(&self.genres, t.known.genres.iter(), &rarity.genres);
        let words = closeness(&self.words, t.words.iter(), &rarity.words);
        let kind = self.kinds.get(&t.known.card.media_type).copied().unwrap_or(0.0) / self.total;
        let years: f64 = self.years.iter().map(|(_, w)| w).sum();
        let year = match t.known.card.year {
            Some(y) if years > 0.0 => self.years.iter().map(|(liked, w)| w * (-f64::from((y - liked).abs()) / 8.0).exp()).sum::<f64>() / years,
            _ => 0.4,
        };
        let rating = t.known.rating.map_or(0.45, |r| ((r - 5.0) / 4.5).clamp(0.0, 1.0));
        // Without genres there is little to go by, so such a title only comes forward when its story fits.
        let known = if t.known.genres.is_empty() { 0.55 } else { 1.0 };
        known * (0.47 * genres + 0.17 * (words * 1.6).min(1.0) + 0.14 * kind + 0.07 * year + 0.15 * rating)
    }
}

/// The cosine between a taste and a title.
fn closeness<'a>(taste: &HashMap<String, f64>, title: impl Iterator<Item = &'a String>, rarity: &HashMap<String, f64>) -> f64 {
    let (mut product, mut size) = (0.0, 0.0);
    for x in title {
        let r = rarity.get(x).copied().unwrap_or(0.0);
        product += taste.get(x).copied().unwrap_or(0.0) * r;
        size += r * r;
    }
    let length: f64 = taste.values().map(|v| v * v).sum();
    if size > 0.0 && length > 0.0 { product / (size.sqrt() * length.sqrt()) } else { 0.0 }
}

fn alike(a: &Title, b: &Title) -> f64 {
    let (x, y): (HashSet<_>, HashSet<_>) = (a.known.genres.iter().collect(), b.known.genres.iter().collect());
    let all = x.union(&y).count();
    if all == 0 { 0.3 } else { x.intersection(&y).count() as f64 / all as f64 }
}

/// A little chance that changes every day, so the row does not look the same for weeks.
fn mood(name: &str, day: i64) -> f64 {
    let hash = name.bytes().fold(day as u64 ^ 0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    (hash >> 40) as f64 / (1_u64 << 24) as f64
}

/// Picks up to `count` of the best, one by one, each a bit different from those before.
fn pick(mut ranked: Vec<(f64, usize)>, all: &[Title], count: usize) -> Vec<(f64, usize)> {
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.truncate(count * 6);
    let mut chosen: Vec<(f64, usize)> = Vec::new();
    let mut series: HashMap<&str, usize> = HashMap::new();
    while chosen.len() < count && !ranked.is_empty() {
        let value = |(fit, i): &(f64, usize)| {
            let near = chosen.iter().rev().take(6).map(|(_, j)| alike(&all[*i], &all[*j])).fold(0.0, f64::max);
            fit - 0.12 * near
        };
        let best = (0..ranked.len()).max_by(|a, b| value(&ranked[*a]).total_cmp(&value(&ranked[*b]))).unwrap_or(0);
        let next = ranked.remove(best);
        // One part of a series is enough.
        let times = series.entry(all[next.1].series.as_str()).or_default();
        *times += 1;
        if *times == 1 {
            chosen.push(next);
        }
    }
    chosen
}

/// How many seasons after the last one watched `candidate` comes: 1 for the very next. Numbers in the names decide, and
/// else the years.
fn continues(candidate: &Title, watched: &[&Title]) -> Option<u32> {
    let number = |t: &Title| -> Option<u32> { t.known.name.split(' ').rev().find_map(|w| w.trim_end_matches(char::is_alphabetic).parse().ok()).filter(|n| (1..40).contains(n)) };
    let same: Vec<&&Title> = watched.iter().filter(|w| w.series == candidate.series).collect();
    let last = same.iter().map(|w| (number(w).unwrap_or(1), w.known.card.year)).max()?;
    match (number(candidate), candidate.known.card.year, last.1) {
        (Some(n), ..) => n.checked_sub(last.0),
        (None, Some(y), Some(before)) => u32::try_from(y - before).ok(),
        _ => None,
    }
    .filter(|steps| *steps > 0)
}

/// Suggestions for someone with these votes, from everything the sources are known to have.
pub fn suggest(known: &[Known], votes: &[Vote], now: i64, count: usize) -> Suggestions {
    let all: Vec<Title> = known.iter().map(|k| Title { known: k, words: story(&k.card), series: plain(&series_name(&k.card.title)) }).collect();
    let by_id: HashMap<(&str, &str), usize> = all.iter().enumerate().map(|(i, t)| ((t.known.card.source_id.as_str(), t.known.card.id.as_str()), i)).collect();
    let by_name: HashMap<&str, usize> = all.iter().enumerate().rev().map(|(i, t)| (t.known.name.as_str(), i)).collect();
    let rarity = Rarity::of(&all);

    // The source may be gone, but the same title from another one tells just as much.
    let names: Vec<String> = votes.iter().map(|v| plain(&v.title)).collect();
    let found: Vec<(usize, f64)> = votes
        .iter()
        .zip(&names)
        .filter_map(|(v, name)| Some((*by_id.get(&(v.source_id.as_str(), v.item_id.as_str())).or_else(|| by_name.get(name.as_str()))?, v.weight)))
        .collect();
    let mut taste = Taste::default();
    for (i, weight) in &found {
        taste.add(&all[*i], *weight, &rarity);
    }
    if taste.total <= 0.0 {
        return Suggestions::default();
    }

    let watched: Vec<&Title> = found.iter().map(|(i, _)| &all[*i]).collect();
    let gone: HashSet<&str> = names.iter().map(String::as_str).chain(watched.iter().map(|t| t.known.name.as_str())).collect();
    let mut once = HashSet::new();
    let open: Vec<usize> = (0..all.len()).filter(|i| !gone.contains(all[*i].known.name.as_str()) && once.insert(all[*i].known.name.as_str())).collect();

    let day = now / 86_400;
    let rank = |taste: &Taste, sequels: bool| -> Vec<(f64, usize)> {
        open.iter()
            .map(|i| {
                let t = &all[*i];
                let related = watched.iter().any(|w| w.series == t.series);
                let bonus = match continues(t, &watched).filter(|_| related && sequels) {
                    // The next season before the one after it.
                    Some(steps) => 0.35 - 0.08 * f64::from(steps.min(4) - 1),
                    None if related => -0.15,
                    None => 0.0,
                };
                (taste.fit(t, &rarity) + bonus + 0.05 * mood(&t.known.name, day), *i)
            })
            .collect()
    };
    let shown = |(fit, i): (f64, usize)| Suggestion { card: all[i].known.card.clone(), fit: (50.0 + 49.0 * fit.clamp(0.0, 1.0).powf(0.75)).round() as u8 };
    let chosen = pick(rank(&taste, true), &all, count);
    let mut out = Suggestions { items: chosen.iter().map(|c| shown(*c)).collect(), ..Suggestions::default() };

    // A second row around the title watched last, when enough is known about it.
    if let Some((last, _)) = found.first().filter(|(i, _)| all[*i].known.genres.len() > 1) {
        let mut alone = Taste::default();
        alone.add(&all[*last], 1.0, &rarity);
        let top: HashSet<usize> = chosen.iter().take(8).map(|(_, i)| *i).collect();
        let near: Vec<(f64, usize)> = rank(&alone, false).into_iter().filter(|(fit, i)| *fit > 0.42 && !top.contains(i)).collect();
        let similar = pick(near, &all, count.min(16));
        if similar.len() >= 6 {
            out.because = Some(all[*last].known.card.title.clone());
            out.similar = similar.into_iter().map(shown).collect();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;
    const NOW: i64 = 20_000 * DAY;

    fn title(name: &str, genres: &[&str], year: i32, story: &str) -> Known {
        let card = Card { id: name.into(), title: name.into(), source_id: "s".into(), media_type: MediaType::Anime, year: Some(year), synopsis: Some(story.into()), ..Card::default() };
        Known { name: plain(name), genres: genres.iter().map(|g| (*g).to_string()).collect(), rating: Some(7.5), card }
    }

    fn library() -> Vec<Known> {
        let mut all = vec![
            title("Love Letters", &["romance", "comedy", "school"], 2019, "Two proud students at a famous academy wait for the other to confess."),
            title("Love Letters Season 2", &["romance", "comedy", "school"], 2020, "The proud students go on waiting."),
            title("Love Letters Season 3", &["romance", "comedy", "school"], 2022, "Who will confess at the academy?"),
            title("Love Letters Season 4", &["romance", "comedy", "school"], 2024, "The proud students have confessed at the academy."),
            title("Quiet Classroom", &["romance", "comedy", "school"], 2021, "A shy student and her loud neighbour share a desk at the academy."),
            title("Summer Notes", &["romance", "drama", "school"], 2018, "A student writes letters she never sends."),
            title("Iron Siege", &["action", "military"], 2020, "Soldiers hold a fortress against machines."),
            title("Blood Harvest", &["horror", "thriller"], 2020, "Something moves in the corn."),
            title("Night Market", &["comedy"], 1984, "Traders and thieves."),
        ];
        for i in 0..30 {
            all.push(title(&format!("Filler {}", ["Alpha", "Beta", "Gamma", "Delta", "Omega"][i % 5].repeat(i / 5 + 1)), &["action", if i % 2 == 0 { "military" } else { "sports" }], 2000 + i as i32 % 20, "A tournament decides everything."));
        }
        all
    }

    fn seen(name: &str, days: i64, share: f64) -> Progress {
        Progress { source_id: "s".into(), item_id: name.into(), episode_id: "1".into(), episode_label: None, title: name.into(), poster_url: None, media_type: "anime".into(),
            position_secs: share * 1400.0, duration_secs: 1400.0, completed: share > 0.92, updated_at: NOW - days * DAY, next: None }
    }

    #[test]
    fn what_is_usually_watched_comes_first() {
        let votes = votes(&[seen("Love Letters Season 2", 0, 1.0), seen("Love Letters", 3, 1.0)], &[], NOW);
        let s = suggest(&library(), &votes, NOW, 10);
        let names: Vec<&str> = s.items.iter().map(|x| x.card.title.as_str()).collect();
        assert_eq!(names[0], "Love Letters Season 3", "the next season is the best guess of all: {names:?}");
        assert!(names[1..3].contains(&"Quiet Classroom") && names[1..4].contains(&"Summer Notes"), "{names:?}");
        assert!(!names.contains(&"Love Letters"), "nothing that has been watched");
        let fit = |n: &str| s.items.iter().find(|x| x.card.title == n).map_or(0, |x| x.fit);
        assert!(fit("Quiet Classroom") > fit("Blood Harvest") + 15, "{names:?}");
        assert!(s.items.iter().all(|x| (50..=99).contains(&x.fit)));
    }

    #[test]
    fn recent_votes_count_more() {
        let old = votes(&[seen("Quiet Classroom", 200, 1.0), seen("Iron Siege", 0, 1.0)], &[], NOW);
        assert!(old[0].weight < old[1].weight / 10.0);
        let s = suggest(&library(), &old, NOW, 5);
        assert!(s.items[0].card.synopsis.as_deref().unwrap_or_default().contains("tournament"), "{:?}", s.items[0].card.title);
    }

    #[test]
    fn a_short_look_is_no_opinion_but_a_listed_title_is() {
        assert!(votes(&[seen("Iron Siege", 0, 0.05)], &[], NOW).is_empty());
        let v = votes(&[], &[("s".into(), "Summer Notes".into(), "Summer Notes".into())], NOW);
        assert_eq!(v.len(), 1);
        assert!(!suggest(&library(), &v, NOW, 5).items.is_empty());
        assert_eq!(suggest(&library(), &[], NOW, 5), Suggestions::default(), "nothing to go by yet");
        // Three hundred episodes are not three hundred opinions.
        let long: Vec<Progress> = (0..300).map(|_| seen("Iron Siege", 0, 1.0)).collect();
        assert!(votes(&long, &[], NOW)[0].weight <= 3.0);
    }

    #[test]
    fn the_row_changes_from_day_to_day_but_not_within_a_day() {
        let v = votes(&[seen("Love Letters", 0, 1.0)], &[], NOW);
        let names = |at: i64| suggest(&library(), &v, at, 12).items.into_iter().map(|x| x.card.title).collect::<Vec<_>>();
        assert_eq!(names(NOW), names(NOW + 3600));
        assert!((1..6).any(|d| names(NOW + d * DAY) != names(NOW)));
    }
}
