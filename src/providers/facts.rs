//! Reads what a title page says besides name and picture: status, season, kind and the like. Sites write these as pairs such
//! as "Status: Completed" in all kinds of markup, so this looks for the well-known labels and checks whether what follows
//! makes sense. Nothing in here knows any particular site.

use super::{AudioKind, documents::Document, rules::squeeze, site::audio_kind};
use regex::Regex;
use scraper::{Html, Node};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// `airing`, `finished` or `upcoming`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When it started: `winter`, `spring`, `summer` or `fall`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<String>,
    /// `series`, `film`, `ova`, `ona` or `special`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episodes: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioKind>,
}

impl Facts {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Keeps what is known already where `newer` says nothing.
    pub fn update(&mut self, newer: &Self) {
        let or = |new: &Option<String>, old: &mut Option<String>| {
            if new.is_some() {
                old.clone_from(new);
            }
        };
        or(&newer.status, &mut self.status);
        or(&newer.season, &mut self.season);
        or(&newer.format, &mut self.format);
        self.episodes = newer.episodes.or(self.episodes);
        for a in &newer.audio {
            if !self.audio.contains(a) {
                self.audio.push(*a);
            }
        }
    }
}

pub fn status(text: &str) -> Option<String> {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    // "Finished Airing" and "Not yet aired" contain the word of the third group.
    let found = if has(&["finished", "completed", "complete", "ended", "canceled", "cancelled"]) {
        "finished"
    } else if has(&["not yet", "upcoming", "announced", "coming soon", "in production", "planned"]) {
        "upcoming"
    } else if has(&["airing", "ongoing", "releasing", "returning", "continuing", "running"]) {
        "airing"
    } else {
        return None;
    };
    Some(found.into())
}

static SEASON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(winter|spring|summer|fall|autumn)\b[\s,-]*((?:19|20)\d{2})?").expect("valid pattern"));
static MONTH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+(?:\d{1,2}(?:st|nd|rd|th)?,?\s+)?((?:19|20)\d{2})|\b((?:19|20)\d{2})-(\d{2})-\d{2}").expect("valid pattern"));

/// "Spring 2020", or a date from which the season follows. The year comes along when there is one.
pub fn season(text: &str) -> Option<(String, Option<i32>)> {
    if let Some(c) = SEASON.captures(text) {
        let name = c[1].to_lowercase();
        return Some((if name == "autumn" { "fall".into() } else { name }, c.get(2).and_then(|y| y.as_str().parse().ok())));
    }
    let c = MONTH.captures(text)?;
    let (month, year) = match (c.get(1), c.get(4)) {
        (Some(m), _) => {
            let names = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
            (names.iter().position(|n| m.as_str().eq_ignore_ascii_case(n))? + 1, c.get(2)?)
        }
        (None, Some(m)) => (m.as_str().parse::<usize>().ok().filter(|m| (1..=12).contains(m))?, c.get(3)?),
        _ => return None,
    };
    let name = ["winter", "spring", "summer", "fall"][(month - 1) / 3];
    Some((name.into(), year.as_str().parse().ok()))
}

pub fn format(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase();
    let found = match t.trim_end_matches('s') {
        "tv" | "serie" | "tv serie" | "tv show" | "show" | "tv short" => "series",
        "movie" | "film" => "film",
        "ova" | "oad" => "ova",
        "ona" => "ona",
        "special" | "tv special" => "special",
        _ => return None,
    };
    Some(found.into())
}

static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(status|premiered|season|aired|air date|first aired|first air date|released?|release date|date aired|type|format|total episodes|episodes?|eps|language|audio)\s*(?::\s*(.*))?$").expect("valid pattern")
});

/// Sorts one pair into the facts. Labels are common words, so only a value that fits counts.
fn take(facts: &mut Facts, year: &mut Option<i32>, label: &str, value: &str) {
    let value = value.trim();
    match label {
        "status" if facts.status.is_none() => facts.status = status(value),
        "premiered" | "season" | "aired" | "air date" | "first aired" | "first air date" | "release" | "released" | "release date" | "date aired" => {
            if let Some((name, y)) = season(value) {
                // "Premiered: Spring 2020" is more exact than a date.
                let exact = label == "premiered";
                if facts.season.is_none() || exact {
                    facts.season = Some(name);
                }
                *year = if exact { y.or(*year) } else { year.or(y) };
            }
        }
        "type" | "format" if facts.format.is_none() => facts.format = format(value),
        "episodes" | "episode" | "total episodes" | "eps" if facts.episodes.is_none() => {
            let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
            facts.episodes = digits.parse().ok().filter(|n| (1..5000).contains(n));
        }
        "language" | "audio" => {
            for part in value.split([',', '/', '&', '|']) {
                if let Some(a) = audio_kind(part).filter(|a| !facts.audio.contains(a)) {
                    facts.audio.push(a);
                }
            }
        }
        _ => {}
    }
}

/// Text of a node and everything in it.
fn text_of(node: ego_tree::NodeRef<Node>) -> String {
    let parts = node.descendants().filter_map(|n| n.value().as_text().map(|t| t.to_string())).collect::<Vec<_>>();
    squeeze(&parts.join(" "))
}

/// What stands behind a label: beside it in the same element, beside that element, or beside the one around it.
fn value_after(label: ego_tree::NodeRef<Node>) -> Option<String> {
    let mut at = label;
    for _ in 0..3 {
        let found = at.next_siblings().take(4).map(text_of).find(|t| t.chars().any(char::is_alphanumeric));
        if let Some(text) = found {
            return Some(text.trim_start_matches([':', ' ']).chars().take(120).collect());
        }
        at = at.parent()?;
    }
    None
}

fn from_html(html: &Html) -> (Facts, Option<i32>) {
    let (mut facts, mut year) = (Facts::default(), None);
    for node in html.tree.nodes() {
        let Some(raw) = node.value().as_text() else { continue };
        if raw.len() > 300 {
            continue;
        }
        let text = squeeze(raw);
        let Some(c) = LABEL.captures(&text) else { continue };
        let label = c[1].to_lowercase();
        match c.get(2).map(|v| v.as_str().trim()).filter(|v| !v.is_empty()) {
            Some(value) => take(&mut facts, &mut year, &label, value),
            None => {
                if let Some(value) = value_after(node) {
                    take(&mut facts, &mut year, &label, &value);
                }
            }
        }
    }
    (facts, year)
}

/// The value of `key` closest to the top, because deeper down stand related titles.
fn shallow<'a>(root: &'a Value, key: &str) -> Option<&'a Value> {
    let mut level = vec![root];
    for _ in 0..6 {
        let hit = level.iter().filter_map(|v| v.get(key)).find(|v| v.is_string() || v.is_number());
        if hit.is_some() {
            return hit;
        }
        level = level.iter().flat_map(|v| v.as_object().into_iter().flat_map(|o| o.values())).filter(|v| v.is_object()).collect();
        if level.is_empty() {
            break;
        }
    }
    None
}

fn from_json(root: &Value) -> (Facts, Option<i32>) {
    const KEYS: [(&str, &str); 14] = [
        ("status", "status"), ("premiered", "premiered"), ("season", "season"), ("aired", "aired"), ("releaseDate", "release date"),
        ("release_date", "release date"), ("first_air_date", "first air date"), ("startDate", "aired"), ("format", "format"), ("type", "type"),
        ("episodes", "episodes"), ("totalEpisodes", "episodes"), ("total_episodes", "episodes"), ("language", "language"),
    ];
    let (mut facts, mut year) = (Facts::default(), None);
    for (key, label) in KEYS {
        if let Some(v) = shallow(root, key) {
            let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
            take(&mut facts, &mut year, label, &text);
        }
    }
    (facts, year)
}

/// The facts on a title page, and the year if they name one.
pub fn read(doc: &Document) -> (Facts, Option<i32>) {
    match doc {
        Document::Html(html) => from_html(html),
        Document::Json(root) => from_json(root),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn html(s: &str) -> (Facts, Option<i32>) {
        from_html(&Html::parse_document(s))
    }

    #[test]
    fn pairs_in_all_kinds_of_markup() {
        let (f, year) = html(
            r#"<h2>Season</h2><h2>Episodes</h2>
               <div class="item"><span class="head">Premiered:</span> <span class="name">Spring 2020</span></div>
               <p>Status: <a href="/s">Finished Airing</a></p>
               <dl><dt>Type</dt><dd>TV</dd><dt>Episodes</dt><dd>12</dd></dl>
               <table><tr><th>Audio</th><td>Sub, Dub</td></tr></table>"#,
        );
        assert_eq!((f.status.as_deref(), f.season.as_deref(), f.format.as_deref(), f.episodes, year), (Some("finished"), Some("spring"), Some("series"), Some(12), Some(2020)));
        assert_eq!(f.audio, [AudioKind::Sub, AudioKind::Dub]);
        let (f, year) = html("<ul><li><b>Aired:</b> Oct 3, 2019 to Dec 26, 2019</li><li>Status: Ongoing</li><li><div><b>Type</b></div><div>OVA</div></li></ul>");
        assert_eq!((f.season.as_deref(), year, f.status.as_deref(), f.format.as_deref()), (Some("fall"), Some(2019), Some("airing"), Some("ova")));
    }

    #[test]
    fn words_that_only_look_like_labels() {
        let (f, year) = html("<h3>Status</h3><p>Everybody wants one.</p><h2>Season</h2><ul><li>Season 1</li></ul><p>Type</p><p>your name</p><p>Release the hounds</p>");
        assert!(f.is_empty() && year.is_none(), "{f:?}");
    }

    #[test]
    fn json_near_the_top_wins() {
        let page = json!({"props": {"title": {"status": "RELEASING", "season": "WINTER", "episodes": 24, "format": "TV", "startDate": "2021-01-11"},
                                     "related": {"items": {"status": "FINISHED"}}}});
        let (f, year) = from_json(&page);
        assert_eq!((f.status.as_deref(), f.season.as_deref(), f.format.as_deref(), f.episodes, year), (Some("airing"), Some("winter"), Some("series"), Some(24), Some(2021)));
    }

    #[test]
    fn dates_and_updates() {
        assert_eq!(season("2020-07-04"), Some(("summer".into(), Some(2020))));
        assert_eq!(season("Autumn"), Some(("fall".into(), None)));
        assert_eq!(season("every season"), None);
        assert_eq!(status("Not yet aired").as_deref(), Some("upcoming"));
        let mut old = Facts { status: Some("airing".into()), episodes: Some(5), audio: vec![AudioKind::Sub], ..Facts::default() };
        old.update(&Facts { status: Some("finished".into()), audio: vec![AudioKind::Dub, AudioKind::Sub], ..Facts::default() });
        assert_eq!((old.status.as_deref(), old.episodes, old.audio.len()), (Some("finished"), Some(5), 2));
    }
}
