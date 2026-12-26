//! Folders on this PC. Scanning adapted from mensonones/rustyfin (MIT).

use super::{
    Browse, Card, CatalogPage, Episode, HomeFeed, Location, MediaDetails, MediaProvider, MediaType, ResolvedStream, Shelf,
    StreamKind, SubtitleTrack,
    facts::Facts,
    genre_list, paginate,
    site::{group_seasons, language_code},
    sort_cards, tmdb,
};
use crate::{
    db::{Library, LocalItem, now},
    error::{AppError, Result},
    media::{ffmpeg, parser},
    proxy::image::hex_digest,
    state::App,
};
use async_trait::async_trait;
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use tracing::{info, warn};

const VIDEO_EXT: &[&str] = &["mp4", "m4v", "mkv", "avi", "mov", "webm", "ts", "m2ts", "mpg", "mpeg", "wmv", "flv", "ogv", "3gp"];
const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp"];
const SUBTITLE_EXT: &[&str] = &["srt", "vtt", "ass", "ssa"];

fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

/// Every video below `root`, without hidden folders, samples and extras.
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            // `file_type` does not follow links, so a link loop cannot trap the scan.
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with(['.', '$']) {
                continue;
            }
            if kind.is_dir() {
                if depth < 8 && !matches!(name.as_str(), "sample" | "samples" | "extras" | "trailers" | "featurettes") {
                    stack.push((path, depth + 1));
                }
            } else if VIDEO_EXT.contains(&ext_of(&path).as_str()) && !name.ends_with("-trailer.mp4") && !name.starts_with("sample.") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn image_named(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().flat_map(|n| IMAGE_EXT.iter().map(move |e| dir.join(format!("{n}.{e}")))).find(|p| p.is_file())
}

/// Artwork next to the file: `Film.jpg`, `Film-poster.jpg`, then `poster.jpg` in the film's or show's folder.
fn find_poster(video: &Path, root: &Path, is_episode: bool) -> Option<PathBuf> {
    let dir = video.parent()?;
    let stem = video.file_stem()?.to_str()?;
    if !is_episode && let Some(p) = image_named(dir, &[stem, &format!("{stem}-poster")]) {
        return Some(p);
    }
    let mut at = dir;
    // The library folder's own picture belongs to no particular title.
    for _ in 0..2 {
        if at == root || !at.starts_with(root) {
            break;
        }
        if let Some(p) = image_named(at, &["poster", "folder", "cover", "show"]) {
            return Some(p);
        }
        if !is_episode {
            break;
        }
        at = at.parent()?;
    }
    None
}

fn scan(library_id: i64, root: &Path, media_type: MediaType) -> Vec<LocalItem> {
    let series = media_type != MediaType::Movie;
    walk(root)
        .into_iter()
        .filter_map(|path| {
            let meta = path.metadata().ok()?;
            let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            let text = path.to_str()?;
            let id = hex_digest(&[text])[..20].to_string();
            let parsed = parser::parse_path(&path, root, series);
            let is_episode = parsed.episode.is_some();
            let group_key = if is_episode {
                format!("s{}", &hex_digest(&[&library_id.to_string(), &parsed.title.to_lowercase()])[..19])
            } else {
                id.clone()
            };
            let (season, episode, episode_title) = parsed.episode.map_or((None, None, None), |(s, e, t)| (Some(s), Some(e), t));
            Some(LocalItem {
                poster_path: find_poster(&path, root, is_episode).and_then(|p| p.to_str().map(str::to_string)),
                path: text.to_string(),
                id,
                library_id,
                group_key,
                title: parsed.title,
                episode_title,
                season,
                episode,
                year: parsed.year,
                size: meta.len() as i64,
                mtime,
                added_at: now(),
            })
        })
        .collect()
}

/// Rescans one folder, then fetches artwork and descriptions if a TMDB key is set.
pub async fn scan_library(app: &App, id: i64) -> Result<usize> {
    let lib = app.db.library(id)?;
    let root = PathBuf::from(&lib.folder_path);
    if !root.is_dir() {
        return Err(AppError::BadRequest(format!("The folder {} is not available", lib.folder_path)));
    }
    let media_type = MediaType::parse(&lib.media_type).unwrap_or_default();
    let items = tokio::task::spawn_blocking(move || scan(id, &root, media_type))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    app.db.replace_local_items(id, &items)?;
    app.cache.forget(&format!("local-{id}"));
    info!("{}: {} videos", lib.name, items.len());
    let task = app.clone();
    tokio::spawn(async move {
        if let Err(e) = tmdb::enrich(&task, id).await {
            warn!("TMDB: {e}");
        }
        task.cache.forget(&format!("local-{id}"));
    });
    Ok(items.len())
}

pub struct LocalProvider {
    app: App,
    library: Library,
}

impl LocalProvider {
    pub fn new(app: App, library: Library) -> Self {
        Self { app, library }
    }

    fn media_type(&self) -> MediaType {
        MediaType::parse(&self.library.media_type).unwrap_or_default()
    }

    fn card(&self, group: &[&LocalItem], meta: Option<&Value>) -> Card {
        let first = group[0];
        let text = |k: &str| meta.and_then(|m| m[k].as_str()).map(str::to_string);
        let is_series = first.episode.is_some();
        let media_type = match (self.media_type(), is_series) {
            (MediaType::Anime, _) => MediaType::Anime,
            (_, true) => MediaType::Tv,
            (_, false) => MediaType::Movie,
        };
        let badge = if is_series {
            Some(if group.len() == 1 { "1 episode".into() } else { format!("{} episodes", group.len()) })
        } else {
            None
        };
        // Own artwork beats TMDB; a video frame is the last resort.
        let art = group.iter().find(|i| i.poster_path.is_some());
        let own = |i: &LocalItem| format!("/api/local/art/{}?v={:x}", i.id, i.mtime);
        Card {
            id: first.group_key.clone(),
            title: text("title").unwrap_or_else(|| first.title.clone()),
            poster: art.map(|i| own(i)).or_else(|| text("poster")).or_else(|| Some(own(first))),
            backdrop: text("backdrop").or_else(|| Some(format!("/api/local/still/{}?w=1280&v={:x}", first.id, first.mtime))),
            year: group.iter().find_map(|i| i.year).or_else(|| meta.and_then(|m| m["year"].as_i64()).map(|y| y as i32)),
            media_type,
            badge,
            rating: text("rating"),
            synopsis: text("synopsis"),
            genres: meta
                .and_then(|m| m["genres"].as_array())
                .map(|g| g.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default(),
            facts: Facts { episodes: is_series.then_some(group.len() as u32), format: Some(if is_series { "series" } else { "film" }.into()), ..Facts::default() },
            ..Card::default()
        }
    }

    /// One card per film or series, newest first.
    fn cards(&self) -> Result<Vec<Card>> {
        let items = self.app.db.local_items(self.library.id)?;
        let meta = self.app.db.local_meta(self.library.id)?;
        let mut groups: Vec<Vec<&LocalItem>> = Vec::new();
        let mut at: HashMap<&str, usize> = HashMap::new();
        for i in &items {
            let n = *at.entry(&i.group_key).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[n].push(i);
        }
        groups.sort_by_key(|g| std::cmp::Reverse(g.iter().map(|i| (i.added_at, i.mtime)).max()));
        Ok(groups.iter().map(|g| self.card(g, meta.get(&g[0].group_key))).collect())
    }

    fn group(&self, key: &str) -> Result<Vec<LocalItem>> {
        let items: Vec<_> = self.app.db.local_items(self.library.id)?.into_iter().filter(|i| i.group_key == key).collect();
        if items.is_empty() { Err(AppError::NotFound("This title is no longer in the folder".into())) } else { Ok(items) }
    }
}

fn track_label(t: &ffmpeg::Track, n: usize) -> String {
    let lang = t.language.as_deref().unwrap_or_default().to_uppercase();
    match (&t.title, lang.is_empty()) {
        (Some(title), true) => title.clone(),
        (Some(title), false) => format!("{lang} • {title}"),
        (None, false) => lang,
        (None, true) => format!("Subtitles {}", n + 1),
    }
}

/// `Film.srt`, `Film.en.srt`, and the same names in a `Subs` folder.
fn sidecar_subtitles(video: &Path) -> Vec<SubtitleTrack> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str())) else { return Vec::new() };
    let mut out = Vec::new();
    for folder in [dir.to_path_buf(), dir.join("Subs"), dir.join("subs"), dir.join("Subtitles")] {
        for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = e.path();
            if !SUBTITLE_EXT.contains(&ext_of(&path).as_str()) {
                continue;
            }
            let Some(rest) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.strip_prefix(stem)) else { continue };
            // "Film 2.srt" does not belong to "Film.mkv".
            if !rest.is_empty() && !rest.starts_with(['.', '_', '-']) {
                continue;
            }
            let tag = rest.trim_matches(['.', '_', '-', ' ']).to_string();
            let location = Location::File(path);
            if !out.iter().any(|t: &SubtitleTrack| t.location == location) {
                out.push(SubtitleTrack {
                    language: language_code(&tag),
                    label: if tag.is_empty() { "Subtitles".into() } else { tag },
                    location,
                });
            }
        }
    }
    // `Subs` and `subs` are the same folder on Windows.
    out.sort_by_key(|t| t.label.clone());
    out.dedup_by(|a, b| a.label == b.label);
    out
}

#[async_trait]
impl MediaProvider for LocalProvider {
    fn lists_say_all(&self) -> bool {
        true
    }

    async fn home(&self) -> Result<HomeFeed> {
        let items: Vec<Card> = self.cards()?.into_iter().take(40).collect();
        let shelves = if items.is_empty() { Vec::new() } else { vec![Shelf { title: self.library.name.clone(), items }] };
        Ok(HomeFeed { shelves })
    }

    async fn catalog(&self, media_type: MediaType, page: u32) -> Result<CatalogPage> {
        self.browse(&Browse { media_type, page, ..Browse::default() }).await
    }

    async fn browse(&self, q: &Browse) -> Result<CatalogPage> {
        let all: Vec<Card> = self.cards()?.into_iter().filter(|c| c.media_type == q.media_type).collect();
        let genres = genre_list(&all);
        let wanted = |c: &Card| q.genre.as_ref().is_none_or(|g| c.genres.iter().any(|x| x.eq_ignore_ascii_case(g)));
        let mut items: Vec<Card> = all.into_iter().filter(wanted).collect();
        sort_cards(&mut items, q.sort.as_deref());
        Ok(CatalogPage { genres, ..paginate(items, q.page) })
    }

    async fn search(&self, query: &str, page: u32) -> Result<CatalogPage> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
        let items = self.cards()?.into_iter().filter(|c| {
            let t = c.title.to_lowercase();
            words.iter().all(|w| t.contains(w.as_str()))
        });
        Ok(paginate(items.collect(), page))
    }

    async fn details(&self, item_id: &str) -> Result<MediaDetails> {
        let items = self.group(item_id)?;
        let meta = self.app.db.local_meta(self.library.id)?;
        let card = self.card(&items.iter().collect::<Vec<_>>(), meta.get(item_id));
        let episodes = items.iter().filter_map(|i| {
            let episode = Episode {
                id: i.id.clone(),
                number: i.episode?,
                title: i.episode_title.clone(),
                thumbnail: Some(format!("/api/local/still/{}?w=360&v={:x}", i.id, i.mtime)),
            };
            Some((i.season.unwrap_or(1), episode))
        });
        let related = self.cards()?.into_iter().filter(|c| c.id != item_id && c.media_type == card.media_type).take(12).collect();
        let cast = meta.get(item_id).and_then(|m| m["cast"].as_array());
        let cast = cast.map(|c| c.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
        Ok(MediaDetails { card, cast, seasons: group_seasons(episodes.collect()), related })
    }

    async fn resolve_streams(&self, item_id: &str, episode_id: Option<&str>) -> Result<Vec<ResolvedStream>> {
        let items = self.group(item_id)?;
        let wanted = episode_id.filter(|e| !e.is_empty());
        let item = items
            .iter()
            .find(|i| wanted.is_none_or(|w| i.id == w))
            .ok_or_else(|| AppError::NotFound("This episode is no longer in the folder".into()))?;
        let path = PathBuf::from(&item.path);
        if !path.is_file() {
            return Err(AppError::NotFound("The file was moved or deleted. Rescan the folder in Settings.".into()));
        }
        let mut subtitles = sidecar_subtitles(&path);
        let probe = ffmpeg::probe_file(&self.app, &path).await.ok();
        for (n, t) in probe.iter().flat_map(|p| p.subtitles.iter().enumerate()) {
            if ffmpeg::is_text_subtitle(&t.codec) {
                subtitles.push(SubtitleTrack {
                    label: track_label(t, n),
                    language: t.language.as_deref().and_then(language_code),
                    location: Location::Embedded { video: path.clone(), index: n },
                });
            }
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(vec![ResolvedStream {
            label: name.chars().take(60).collect(),
            kind: StreamKind::File,
            quality: probe.filter(|p| p.height > 0).map(|p| format!("{}p", p.height)),
            location: Location::File(path),
            headers: Vec::new(),
            audio: None,
            subtitles,
        }])
    }

    fn media_types(&self) -> Vec<MediaType> {
        vec![self.media_type()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn new(files: &[&str]) -> Self {
            let root = std::env::temp_dir().join(format!("rustflix-scan-{:016x}", rand::random::<u64>()));
            for f in files {
                let p = root.join(f);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, b"x").unwrap();
            }
            Self(root)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn series_are_grouped_and_artwork_is_found() {
        let d = Dir::new(&[
            "Show (2010)/poster.jpg",
            "Show (2010)/Season 1/Show S01E01.mkv",
            "Show (2010)/Season 1/Show S01E02 - Two.mkv",
            "Show (2010)/Season 2/show.s02e01.mp4",
            "Show (2010)/Extras/Interview.mp4",
            ".hidden/x S01E01.mkv",
            "notes.txt",
        ]);
        let items = scan(1, &d.0, MediaType::Tv);
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|i| i.group_key == items[0].group_key), "{items:?}");
        assert!(items.iter().all(|i| i.poster_path.as_deref().is_some_and(|p| p.ends_with("poster.jpg"))));
        assert_eq!(items[1].episode_title.as_deref(), Some("Two"));
    }

    #[test]
    fn films_do_not_share_the_library_picture() {
        let d = Dir::new(&["poster.jpg", "A (2001).mkv", "A (2001).jpg", "B/B.mkv", "B/folder.png", "C.mkv"]);
        let items = scan(1, &d.0, MediaType::Movie);
        let art: Vec<_> = items
            .iter()
            .map(|i| (i.title.as_str(), i.poster_path.as_ref().map(|p| Path::new(p).file_name().unwrap().to_str().unwrap().to_string())))
            .collect();
        assert_eq!(art, [("A", Some("A (2001).jpg".into())), ("B", Some("folder.png".into())), ("C", None)]);
    }

    #[test]
    fn subtitles_next_to_the_video() {
        let d = Dir::new(&["Film.mkv", "Film.srt", "Film.en.srt", "Film 2.srt", "Subs/Film.French.ass"]);
        let t = sidecar_subtitles(&d.0.join("Film.mkv"));
        let brief: Vec<_> = t.iter().map(|t| (t.label.as_str(), t.language.as_deref())).collect();
        assert_eq!(brief, [("French", Some("fr")), ("Subtitles", None), ("en", Some("en"))]);
    }
}
