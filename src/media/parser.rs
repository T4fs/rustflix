//! Titles, years and episode numbers from file and folder names. Adapted from mensonones/rustyfin (MIT).

use regex::Regex;
use std::{path::Path, sync::LazyLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// Film title, or the series title for an episode.
    pub title: String,
    pub year: Option<i32>,
    /// `(season, episode, episode title)`.
    pub episode: Option<(i32, i32, Option<String>)>,
}

/// Release words that mark the end of a title.
const RELEASE_TAGS: &[&str] = &[
    "480p", "576p", "720p", "1080p", "1080i", "2160p", "4k", "uhd", "bluray", "blu-ray", "bdrip", "brrip", "bd", "webrip",
    "web-dl", "webdl", "web", "hdtv", "dvdrip", "dvd", "remux", "x264", "x265", "h264", "h265", "hevc", "av1", "hdr",
    "hdr10", "dv", "10bit", "8bit", "aac", "ac3", "dts", "flac", "opus", "dual", "multi", "proper", "repack", "extended",
    "unrated", "remastered", "imax", "nf", "amzn", "dsnp",
];

macro_rules! pattern {
    ($name:ident, $re:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).expect("valid pattern"));
    };
}

pattern!(SXXEYY, r"(?i)(?:\bs(\d{1,2})[ ._-]?e(\d{1,4})|\b(\d{1,2})x(\d{2,3}))(?:v\d)?\b");
pattern!(LONG_EPISODE, r"(?i)\b(?:season|s)\s*(\d{1,2})\W{0,3}(?:episode|ep|e)\s*(\d{1,4})\b");
pattern!(EPISODE_ONLY, r"(?i)(?:\s-\s*|\b(?:episode|ep|e)\s*\.?\s*)(\d{1,4})(?:v\d)?(?:\s|$)");
pattern!(LEADING_NUMBER, r"^(\d{1,3})(?:\s*[-.]\s*|\s+|$)");
pattern!(YEAR, r"(?:^|[\s(\[])((?:19|20)\d{2})(?:$|[\s)\]])");
pattern!(SEASON_DIR, r"(?i)^(?:(?:season|series|s)\s*(\d+)|specials?)$");
pattern!(SEASON_SUFFIX, r"(?i)\s+(?:season|s)\s*(\d{1,2})$");
pattern!(BRACKETS, r"\[[^\]]*\]");

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Dots are separators only in names without spaces ("The.Film.2020").
fn normalize(raw: &str) -> String {
    let s = if raw.contains(' ') { raw.replace('_', " ") } else { raw.replace(['.', '_'], " ") };
    squeeze(&s)
}

fn clean_title(raw: &str) -> String {
    let text = normalize(&BRACKETS.replace_all(raw, " "));
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '-').to_lowercase();
        if RELEASE_TAGS.contains(&bare.as_str()) {
            break;
        }
        words.push(word);
    }
    words.join(" ").trim_matches(|c: char| c.is_whitespace() || "-([{".contains(c)).to_string()
}

fn find_year(s: &str) -> Option<i32> {
    YEAR.captures(s).and_then(|c| c[1].parse().ok())
}

fn strip_year(s: &str) -> String {
    let Some(m) = YEAR.captures(s).and_then(|c| c.get(1)) else { return s.to_string() };
    // A title that is only a year ("1917") keeps it.
    let rest = format!("{}{}", &s[..m.start()], &s[m.end()..]);
    let rest = squeeze(&rest.replace("()", " ").replace("[]", " "));
    let rest = rest.trim_matches(|c: char| "([ )]-".contains(c)).to_string();
    if rest.is_empty() { s.to_string() } else { rest }
}

fn num(s: &str) -> i32 {
    s.parse().unwrap_or(0)
}

/// `root` is the library folder: names above it never become titles. `series` libraries also accept
/// "Show - 05" and "05.mkv" as episodes, which would be too eager for films.
pub fn parse_path(path: &Path, root: &Path, series: bool) -> Parsed {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let dirs: Vec<&str> = path
        .parent()
        .and_then(|p| p.strip_prefix(root).ok())
        .into_iter()
        .flat_map(|p| p.components().rev())
        .filter_map(|c| c.as_os_str().to_str())
        .collect();
    parse_name(stem, &dirs, series)
}

/// `dirs` lists the containing folders, nearest first.
pub fn parse_name(stem: &str, dirs: &[&str], series: bool) -> Parsed {
    let name = normalize(&BRACKETS.replace_all(stem, " "));
    let season_dir = dirs.first().and_then(|d| SEASON_DIR.captures(d.trim()));
    let folder_season = season_dir.as_ref().map(|c| c.get(1).map_or(0, |n| num(n.as_str())));
    let show_dir = dirs.get(usize::from(season_dir.is_some())).copied();

    // (start of the marker, end of the marker, season, episode)
    let marker = SXXEYY
        .captures(&name)
        .and_then(|c| {
            let m = c.get(0)?;
            let (s, e) = (c.get(1).or(c.get(3))?, c.get(2).or(c.get(4))?);
            Some((m.start(), m.end(), num(s.as_str()), num(e.as_str())))
        })
        .or_else(|| {
            let c = LONG_EPISODE.captures(&name)?;
            let m = c.get(0)?;
            Some((m.start(), m.end(), num(&c[1]), num(&c[2])))
        })
        .or_else(|| {
            if !series {
                return None;
            }
            let c = EPISODE_ONLY.captures(&name).or_else(|| LEADING_NUMBER.captures(&name))?;
            let (m, n) = (c.get(0)?, c.get(1)?);
            // "Show - 2019" is a year, not episode 2019.
            (n.len() < 4 || !matches!(num(n.as_str()), 1900..=2099))
                .then(|| (m.start(), m.end(), folder_season.unwrap_or(1), num(n.as_str())))
        });

    if let Some((start, end, mut season, episode)) = marker {
        let before = clean_title(&name[..start]);
        let after = clean_title(&name[end..]);
        let raw = if before.is_empty() { show_dir.map(clean_title).unwrap_or_default() } else { before };
        let year = find_year(&raw).or_else(|| find_year(&normalize(show_dir.unwrap_or(""))));
        let mut title = strip_year(&raw);
        // "Show S2 - 05": the season is part of the name.
        if let Some(c) = SEASON_SUFFIX.captures(&title.clone()) {
            if folder_season.is_none() && season == 1 {
                season = num(&c[1]);
            }
            title.truncate(c.get(0).map_or(title.len(), |m| m.start()));
        }
        if title.is_empty() {
            title = "Unknown series".into();
        }
        return Parsed { title, year, episode: Some((season, episode, (!after.is_empty()).then_some(after))) };
    }

    // Film: the last plausible year ends the title ("Blade Runner 2049 (2017)").
    let (mut year, mut cut) = (None, name.len());
    let mut from = 0;
    while let Some(c) = YEAR.captures_at(&name, from) {
        let m = c.get(1).expect("group 1 always takes part");
        if m.start() > 0 {
            year = m.as_str().parse().ok();
            cut = m.start();
        }
        from = m.end();
    }
    let mut title = clean_title(&name[..cut]);
    if title.is_empty() {
        title = clean_title(&name);
    }
    if title.is_empty() {
        title = stem.to_string();
    }
    Parsed { title, year, episode: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(name: &str) -> (String, Option<i32>) {
        let p = parse_name(name, &[], false);
        assert_eq!(p.episode, None, "{name}");
        (p.title, p.year)
    }

    fn ep(name: &str, dirs: &[&str]) -> (String, i32, i32, Option<String>, Option<i32>) {
        let p = parse_name(name, dirs, true);
        let (s, e, t) = p.episode.unwrap_or_else(|| panic!("{name} is an episode"));
        (p.title, s, e, t, p.year)
    }

    #[test]
    fn films() {
        assert_eq!(film("The.Film.2019.1080p.BluRay.x264-GRP"), ("The Film".into(), Some(2019)));
        assert_eq!(film("Blade Runner 2049 (2017)"), ("Blade Runner 2049".into(), Some(2017)));
        assert_eq!(film("2012 (2009) [1080p]"), ("2012".into(), Some(2009)));
        assert_eq!(film("1917"), ("1917".into(), None));
        assert_eq!(film("home_video"), ("home video".into(), None));
    }

    #[test]
    fn episodes() {
        assert_eq!(ep("Show.Name.S01E02.Pilot.720p.WEB", &[]), ("Show Name".into(), 1, 2, Some("Pilot".into()), None));
        assert_eq!(ep("Show (2019) - 1x05", &[]), ("Show".into(), 1, 5, None, Some(2019)));
        assert_eq!(ep("S02E10", &["Season 2", "My Show (2004)"]), ("My Show".into(), 2, 10, None, Some(2004)));
        assert_eq!(ep("03 - The Title", &["Season 3", "My Show"]), ("My Show".into(), 3, 3, Some("The Title".into()), None));
    }

    #[test]
    fn anime_names() {
        assert_eq!(ep("[Group] Some Anime - 07 [1080p][ABCD1234]", &[]), ("Some Anime".into(), 1, 7, None, None));
        assert_eq!(ep("[Group] Some Anime S2 - 07v2 (1080p)", &[]), ("Some Anime".into(), 2, 7, None, None));
        assert_eq!(ep("Long Runner - 1071", &[]), ("Long Runner".into(), 1, 1071, None, None));
        assert_eq!(parse_name("Some Film - 2019", &[], true).episode, None);
    }

    #[test]
    fn folders_above_the_library_are_ignored() {
        let root = Path::new("/media/TV");
        let p = parse_path(&root.join("S01E01.mkv"), root, true);
        assert_eq!(p.title, "Unknown series");
        let p = parse_path(&root.join("Show").join("Season 1").join("S01E01.mkv"), root, true);
        assert_eq!(p.title, "Show");
    }
}
