//! Streams, transcoding, watch progress, My List and pictures of local files.

use super::{browse::ItemQuery, find_source};
use crate::{
    db::{ListEntry, Progress},
    error::{AppError, Result},
    media::{
        ffmpeg,
        range,
        transcode::parse_segment,
    },
    providers::{AudioKind, Location, ResolvedStream, StreamKind, SubtitleTrack, provider, sources},
    proxy::{
        self,
        fetch::clean_headers,
        hls::Audience,
        image::{convert, hex_digest, jpeg_response, not_modified, snap_width, write_cache},
        registry::{Kind, Remote, Target},
    },
    profiles::Viewer,
    state::App,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use futures::{StreamExt, future::join_all, stream::FuturesUnordered};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use tracing::{info, warn};
use url::Url;

#[derive(Serialize)]
struct Subtitle {
    label: String,
    language: Option<String>,
    url: String,
}

#[derive(Serialize)]
struct AudioTrack {
    index: usize,
    label: String,
}

/// One entry of the server switcher.
#[derive(Serialize)]
pub struct Playable {
    id: String,
    label: String,
    quality: Option<String>,
    audio: Option<AudioKind>,
    /// Missing when only the transcoder can read the format.
    direct_url: Option<String>,
    /// Missing when FFmpeg is not installed.
    safe_url: Option<String>,
    recommended: &'static str,
    reason: Option<String>,
    /// The server chosen by hand the last time.
    favourite: bool,
    /// Whether it delivered video a moment ago; missing when that was not tried.
    works: Option<bool>,
    audio_tracks: Vec<AudioTrack>,
    subtitles: Vec<Subtitle>,
}

#[derive(Deserialize)]
pub struct StreamQuery {
    source: String,
    item: String,
    episode: Option<String>,
    /// This browser plays WebM by itself.
    #[serde(default)]
    webm: u8,
}

fn subtitle(app: &App, source: &str, allow_private: bool, headers: &[(String, String)], t: &SubtitleTrack) -> Option<Subtitle> {
    let target = match &t.location {
        Location::File(p) => Target::File(p.clone()),
        Location::Embedded { video, index } => Target::Embedded { video: video.clone(), index: *index },
        Location::Url(u) => Target::Remote(Remote {
            url: crate::net::parse_url(u, allow_private).ok()?,
            headers: headers.to_vec(),
            client_key: source.to_string(),
            allow_private,
        }),
    };
    let stream = app.streams.register(Kind::Subtitle, target);
    Some(Subtitle { label: t.label.clone(), language: t.language.clone(), url: format!("/api/proxy/subtitle?token={}", stream.token) })
}

fn audio_tracks(p: &ffmpeg::Probe) -> Vec<AudioTrack> {
    let label = |i: usize, t: &ffmpeg::Track| {
        let parts = [t.language.clone().map(|l| l.to_uppercase()), t.title.clone()];
        let text = parts.into_iter().flatten().collect::<Vec<_>>().join(" • ");
        if text.is_empty() { format!("Track {}", i + 1) } else { text }
    };
    p.audio.iter().enumerate().map(|(index, t)| AudioTrack { index, label: label(index, t) }).collect()
}

/// Registers a stream and describes how the iPad can play it.
async fn playable(app: &App, source: &str, s: ResolvedStream, webm: bool) -> Option<Playable> {
    let access = app.access_for(source);
    let has_ffmpeg = app.tools().ffmpeg.is_some();
    let (target, headers) = match &s.location {
        Location::Url(raw) => {
            let url: Url = crate::net::parse_url(raw, access.allow_private).ok()?;
            // The stream's own headers win over the connection's.
            let own = access.headers_for(&url).into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
            let headers = clean_headers(own.into_iter().chain(s.headers.clone()));
            let remote = Remote { url, headers: headers.clone(), client_key: source.to_string(), allow_private: access.allow_private };
            (Target::Remote(remote), headers)
        }
        Location::File(path) => (Target::File(path.clone()), Vec::new()),
        Location::Embedded { .. } => return None,
    };
    let (kind, direct) = match s.kind {
        StreamKind::Hls => (Kind::Hls, Some("hls")),
        StreamKind::Dash => (Kind::Dash, None),
        StreamKind::File => (Kind::Progressive, Some("media")),
    };
    // Only local files are probed up front; for remote ones that would delay the start.
    let mut reason = None;
    let mut tracks = Vec::new();
    let mut direct_ok = direct.is_some();
    match &s.location {
        Location::File(path) => {
            if let Ok(p) = ffmpeg::probe_file(app, path).await {
                reason = p.ipad_problem(true);
                tracks = audio_tracks(&p);
            }
        }
        Location::Url(u) => {
            let path = u.split(['?', '#']).next().unwrap_or(u).to_ascii_lowercase();
            if s.kind == StreamKind::Dash {
                reason = Some("DASH streams do not play on every device".into());
            } else if s.kind == StreamKind::File && !(webm && path.ends_with(".webm")) && [".mkv", ".webm", ".avi", ".ts"].iter().any(|e| path.ends_with(e)) {
                reason = Some("This file format does not play on every device".into());
                direct_ok = false;
            }
        }
        Location::Embedded { .. } => {}
    }
    let stream = app.streams.register(kind, target);
    let token = &stream.token;
    Some(Playable {
        id: token.clone(),
        direct_url: direct.filter(|_| direct_ok).map(|d| match d {
            "hls" => format!("/api/proxy/hls/{token}/master.m3u8"),
            d => format!("/api/proxy/{d}/{token}"),
        }),
        safe_url: has_ffmpeg.then(|| format!("/api/transcode/{token}/index.m3u8")),
        recommended: if reason.is_some() && has_ffmpeg { "safe" } else { "direct" },
        reason,
        favourite: false,
        works: None,
        audio_tracks: tracks,
        subtitles: s.subtitles.iter().take(40).filter_map(|t| subtitle(app, source, access.allow_private, &headers, t)).collect(),
        label: s.label,
        quality: s.quality,
        audio: s.audio,
    })
}

pub async fn streams(State(app): State<App>, Query(q): Query<StreamQuery>) -> Result<Json<Vec<Playable>>> {
    let start = Instant::now();
    let source = find_source(&app, &q.source)?;
    let episode = q.episode.as_deref().filter(|e| !e.is_empty());
    let own = async {
        let p = provider(&app, &q.source)?;
        // The sniffer alone may take 15 seconds.
        tokio::time::timeout(Duration::from_secs(50), p.resolve_streams(&q.item, episode))
            .await
            .map_err(|_| AppError::Upstream("The site took too long to answer".into()))?
    };
    // Stremio ids are shared between add-ons, so a catalog add-on can be paired with a stream add-on.
    let foreign = async {
        let Some((kind, id)) = q.item.split_once('|').filter(|_| source.kind == "stremio") else { return Vec::new() };
        let others = sources(&app).unwrap_or_default().into_iter().filter(|s| s.kind == "stremio" && s.id != source.id);
        let work = others.map(|s| {
            let app = &app;
            async move {
                let load = async { provider(app, &s.id)?.streams_for_foreign(kind, episode.unwrap_or(id)).await };
                let found = tokio::time::timeout(Duration::from_secs(15), load).await.ok()?.ok()?;
                Some((s, found))
            }
        });
        join_all(work).await.into_iter().flatten().collect()
    };
    let (own, foreign) = tokio::join!(own, foreign);
    let mut out = Vec::new();
    let mut problem = None;
    match own {
        Ok(list) => {
            for s in list {
                out.extend(playable(&app, &q.source, s, q.webm == 1).await);
            }
        }
        Err(e) => problem = Some(e),
    }
    for (s, list) in foreign {
        for mut x in list {
            x.label = format!("{}: {}", s.name, x.label);
            out.extend(playable(&app, &s.id, x, q.webm == 1).await);
        }
    }
    if out.is_empty() {
        let e = problem.unwrap_or_else(|| AppError::NotFound("No playable stream was found for this title".into()));
        warn!("No video found after {:.1} s: {e}", start.elapsed().as_secs_f32());
        return Err(e);
    }
    out.truncate(24);
    // Now it is known in which languages this title can be heard, which the filters want to know.
    let mut heard: Vec<AudioKind> = Vec::new();
    for a in out.iter().filter_map(|p| p.audio) {
        if !heard.contains(&a) {
            heard.push(a);
        }
    }
    let _ = app.db.note_audio(&q.source, &q.item, &heard);
    let found = start.elapsed().as_secs_f32();
    let out = best_first(&app, &q.source, out).await;
    if out.len() > 1 {
        let dead = out.iter().filter(|p| p.works == Some(false)).count();
        info!("Found {} servers in {found:.1} s and tried them in {:.1} s; {dead} do not answer", out.len(), start.elapsed().as_secs_f32() - found);
    }
    Ok(Json(out))
}

// ---- choosing the best server -------------------------------------------------------------------

/// How long one server may take to prove itself; all are tried at the same time.
const TRIAL: Duration = Duration::from_secs(5);
const TRIAL_BYTES: u64 = 3 * 1024 * 1024;
const MAX_TRIALS: usize = 10;
/// Once a server is clearly good enough, the others get this much longer to be better.
const LAST_CALL: Duration = Duration::from_millis(700);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Speed {
    /// Bytes per second.
    rate: f64,
    /// Seconds of video received per second. Below about 1.5 playback stutters.
    ahead: f64,
    /// Starts the way browsers expect, so it needs no converting.
    plain: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Trial {
    Untried,
    Failed,
    Worked(Speed),
}

/// Whether a piece of video starts like MPEG-TS, MP4 or sound alone. Some servers put something else in front of it;
/// FFmpeg copes with that, browsers do not.
fn starts_like_video(start: &[u8]) -> bool {
    const BOXES: [&[u8]; 9] = [b"ftyp", b"styp", b"moof", b"sidx", b"moov", b"mdat", b"emsg", b"prft", b"free"];
    let ts = start.first() == Some(&0x47) && start.get(188).is_none_or(|b| *b == 0x47);
    let sound = start.starts_with(b"ID3") || matches!(start, [0xff, b, ..] if b & 0xe0 == 0xe0);
    ts || sound || start.get(4..8).is_some_and(|t| BOXES.contains(&t))
}

/// A web page or an error message in the place of a video.
fn is_text(start: &[u8]) -> bool {
    matches!(start.iter().find(|b| !b.is_ascii_whitespace()), Some(b'<' | b'{'))
}

/// Downloads part of `url` and times it. `seconds` is how much video the whole address holds, if known; what is `secret`
/// (encrypted) cannot be looked at.
async fn time_download(app: &App, remote: &Remote, url: &Url, seconds: Option<f64>, secret: bool) -> Option<Speed> {
    let mut headers = HeaderMap::new();
    if seconds.is_none() {
        headers.insert(header::RANGE, format!("bytes=0-{}", TRIAL_BYTES - 1).parse().ok()?);
    }
    let start = Instant::now();
    let mut resp = proxy::fetch::get(app, remote, url, &headers).await.ok()?;
    let length = resp.content_length();
    let mut bytes = 0_u64;
    let mut whole = false;
    let mut first: Vec<u8> = Vec::new();
    while bytes < TRIAL_BYTES && start.elapsed() < TRIAL / 2 {
        match tokio::time::timeout(TRIAL / 2, resp.chunk()).await {
            Ok(Ok(Some(c))) => {
                bytes += c.len() as u64;
                if first.len() < 189 {
                    first.extend(c.iter().take(400));
                }
            }
            Ok(Ok(None)) => {
                whole = true;
                break;
            }
            Ok(Err(_)) => return None,
            Err(_) => break,
        }
    }
    if bytes == 0 || (!secret && is_text(&first)) {
        return None;
    }
    let took = start.elapsed().as_secs_f64().max(0.001);
    let rate = bytes as f64 / took;
    let ahead = match (seconds, length) {
        (Some(s), _) if whole => s / took,
        (Some(s), Some(l)) if l > 0 => s * (bytes as f64 / l as f64) / took,
        // Without a duration, assume an ordinary 4 Mbit/s film.
        _ => rate / 500_000.0,
    };
    Some(Speed { rate, ahead, plain: secret || starts_like_video(&first) })
}

/// Tries one server the way the player would: playlist, quality, then a piece of video.
async fn try_server(app: &App, token: &str) -> Option<Speed> {
    let stream = app.streams.get(token).ok()?;
    let Target::Remote(remote) = &stream.target else { return Some(Speed { rate: f64::MAX, ahead: f64::MAX, plain: true }) };
    if stream.kind != Kind::Hls {
        return time_download(app, remote, &remote.url, None, false).await;
    }
    let mut url = remote.url.clone();
    for _ in 0..2 {
        let resp = proxy::fetch::get(app, remote, &url, &HeaderMap::new()).await.ok()?;
        let base = resp.url().clone();
        let body = crate::net::read_limited(resp, 16 * 1024 * 1024).await.ok()?;
        let text = String::from_utf8_lossy(&body);
        let list = proxy::hls::rewrite(&text, &base, Audience::Transcoder, |_, u| u.to_string()).ok()?;
        let lines: Vec<&str> = list.lines().collect();
        let addresses: Vec<usize> = (0..lines.len()).filter(|i| !lines[*i].starts_with('#')).collect();
        // The first segments are often short intros.
        let at = *addresses.get(2).or(addresses.last())?;
        url = Url::parse(lines[at]).ok()?;
        let info = lines[..at].iter().rev().find_map(|l| l.strip_prefix("#EXTINF:"));
        if let Some(info) = info {
            let seconds = info.split(',').next()?.trim().parse().ok()?;
            let key = lines[..at].iter().rev().find_map(|l| l.strip_prefix("#EXT-X-KEY:"));
            let secret = key.is_some_and(|k| !k.contains("METHOD=NONE"));
            return time_download(app, remote, &url, Some(seconds), secret).await;
        }
    }
    None
}

/// Dub plays before sub.
fn language(audio: Option<AudioKind>) -> u8 {
    match audio {
        Some(AudioKind::Dub) => 0,
        Some(AudioKind::Sub) => 1,
        None => 2,
    }
}

/// Sort key, best first: working servers, then dub before sub, then the one chosen by hand, then those that need no
/// converting, then those fast enough, then the fastest. What was not tried comes after what is known to be good.
fn preference(p: &Playable, trial: Trial) -> (bool, u8, bool, bool, bool, f64) {
    let speed = match trial {
        Trial::Worked(s) => s,
        _ => Speed { rate: 0.0, ahead: 0.0, plain: true },
    };
    (trial == Trial::Failed, language(p.audio), !p.favourite, !speed.plain, speed.ahead < 1.5, -speed.rate)
}

const SERVERS: &str = "servers";

/// Marks the server chosen by hand. Its number or address may change from title to title, so without an exact match the
/// letters decide.
fn mark_favourite(app: &App, source: &str, list: &mut [Playable]) {
    let Some(name) = app.db.setting::<HashMap<String, String>>(SERVERS).and_then(|mut all| all.remove(source)) else { return };
    let letters = |s: &str| s.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect::<String>();
    let wanted = letters(&name);
    let exact = list.iter().any(|p| p.label.eq_ignore_ascii_case(&name));
    for p in list {
        p.favourite = if exact { p.label.eq_ignore_ascii_case(&name) } else { wanted.len() > 3 && letters(&p.label) == wanted };
    }
}

#[derive(Deserialize)]
pub struct ServerChoice {
    source: String,
    label: String,
}

/// Remembers the server chosen by hand. From then on it is the first choice for this source, on every device.
pub async fn choose_server(State(app): State<App>, Json(c): Json<ServerChoice>) -> Result<StatusCode> {
    find_source(&app, &c.source)?;
    let mut all = app.db.setting::<HashMap<String, String>>(SERVERS).unwrap_or_default();
    all.insert(c.source, c.label.trim().chars().take(80).collect());
    app.db.set_setting(SERVERS, &all)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Puts the server that should play by default first.
async fn best_first(app: &App, source: &str, mut list: Vec<Playable>) -> Vec<Playable> {
    mark_favourite(app, source, &mut list);
    if list.len() < 2 {
        return list;
    }
    let best = list.iter().map(|p| language(p.audio)).min().unwrap_or(0);
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by_key(|i| !list[*i].favourite);
    let mut running: FuturesUnordered<_> = order
        .into_iter()
        .take(MAX_TRIALS)
        .map(|i| {
            let token = list[i].id.clone();
            async move { (i, tokio::time::timeout(TRIAL, try_server(app, &token)).await.ok().flatten()) }
        })
        .collect();
    let mut trials = vec![Trial::Untried; list.len()];
    let mut end = tokio::time::Instant::now() + TRIAL + LAST_CALL;
    while let Ok(Some((i, speed))) = tokio::time::timeout_at(end, running.next()).await {
        trials[i] = speed.map_or(Trial::Failed, Trial::Worked);
        let good = speed.is_some_and(|s| s.plain && s.ahead >= 1.5) && language(list[i].audio) == best;
        if good && list[i].favourite {
            break;
        }
        if good && speed.is_some_and(|s| s.ahead >= 4.0) {
            end = end.min(tokio::time::Instant::now() + LAST_CALL);
        }
    }
    let mut ranked: Vec<_> = list.into_iter().zip(trials).collect();
    ranked.sort_by(|(a, x), (b, y)| {
        let (a, b) = (preference(a, *x), preference(b, *y));
        (a.0, a.1, a.2, a.3, a.4).cmp(&(b.0, b.1, b.2, b.3, b.4)).then(a.5.total_cmp(&b.5))
    });
    let finish = |(mut p, trial): (Playable, Trial)| {
        match trial {
            Trial::Untried => {}
            Trial::Failed => p.works = Some(false),
            Trial::Worked(s) => {
                p.works = Some(true);
                if !s.plain && p.safe_url.is_some() {
                    p.recommended = "safe";
                    p.reason.get_or_insert_with(|| "Browsers do not understand what this server sends".into());
                }
            }
        }
        p
    };
    ranked.into_iter().map(finish).collect()
}

#[derive(Serialize)]
pub struct Check {
    /// `null` means it should play directly.
    problem: Option<String>,
    audio_tracks: Vec<AudioTrack>,
    details: ffmpeg::Probe,
}

/// Looks inside a stream after direct playback failed, to tell why.
pub async fn check(State(app): State<App>, Path(token): Path<String>) -> Result<Json<Check>> {
    let stream = app.streams.get(&token)?;
    let p = ffmpeg::probe(&app, &stream).await?;
    Ok(Json(Check { problem: p.ipad_problem(stream.kind == Kind::Progressive), audio_tracks: audio_tracks(&p), details: p }))
}

// ---- transcoding --------------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct TranscodeQuery {
    #[serde(default)]
    client: String,
    #[serde(default)]
    audio: usize,
    /// Resume position in seconds.
    t: Option<f64>,
}

pub async fn transcode_playlist(
    State(app): State<App>,
    Path(token): Path<String>,
    Query(q): Query<TranscodeQuery>,
) -> Result<Response> {
    let stream = app.streams.get(&token)?;
    let start = q.t.filter(|t| t.is_finite() && *t > 0.0);
    let text = app.transcoder.playlist(&app, &stream, &q.client, q.audio.min(63), start).await?;
    proxy::text_response(text, proxy::HLS_MIME)
}

pub async fn transcode_segment(
    State(app): State<App>,
    Path((key, file)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let n = parse_segment(&file).ok_or_else(|| AppError::NotFound("Unknown segment".into()))?;
    let path = app.transcoder.segment(&app, &key, n).await?;
    range::serve_file(&path, &headers).await
}

#[derive(Deserialize)]
pub struct StopBody {
    client: String,
}

pub async fn stop_transcode(State(app): State<App>, Json(b): Json<StopBody>) -> StatusCode {
    app.transcoder.stop_client(&b.client).await;
    StatusCode::NO_CONTENT
}

// ---- progress and My List -----------------------------------------------------------------------

/// Pictures are stored as the local paths this server handed out; anything else is dropped.
fn own_picture(url: Option<String>) -> Option<String> {
    url.filter(|u| u.starts_with("/api/proxy/image?") || u.starts_with("/api/local/"))
}

pub async fn item_progress(State(app): State<App>, Viewer(profile): Viewer, Query(q): Query<ItemQuery>) -> Result<Json<Vec<Progress>>> {
    Ok(Json(app.db.item_progress(profile, &q.source, &q.item)?))
}

pub async fn save_progress(State(app): State<App>, Viewer(profile): Viewer, Json(mut p): Json<Progress>) -> Result<StatusCode> {
    let sane = |x: f64| x.is_finite() && (0.0..=864_000.0).contains(&x);
    if p.source_id.is_empty() || p.item_id.is_empty() || p.title.is_empty() || !sane(p.position_secs) || !sane(p.duration_secs) {
        return Err(AppError::BadRequest("Incomplete progress".into()));
    }
    p.poster_url = own_picture(p.poster_url);
    if let Some(n) = &mut p.next {
        n.poster_url = own_picture(n.poster_url.take());
    }
    // The credits count as watched.
    p.completed |= p.duration_secs > 60.0 && p.position_secs >= p.duration_secs * 0.93;
    app.touch();
    app.db.save_progress(profile, &p)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn hide_progress(State(app): State<App>, Viewer(profile): Viewer, Query(q): Query<ItemQuery>) -> Result<StatusCode> {
    app.db.hide_progress(profile, &q.source, &q.item)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn my_list(State(app): State<App>, Viewer(profile): Viewer) -> Result<Json<Vec<ListEntry>>> {
    Ok(Json(app.db.my_list(profile)?))
}

pub async fn add_to_list(State(app): State<App>, Viewer(profile): Viewer, Json(mut e): Json<ListEntry>) -> Result<StatusCode> {
    if e.source_id.is_empty() || e.item_id.is_empty() || e.title.is_empty() {
        return Err(AppError::BadRequest("Incomplete entry".into()));
    }
    e.poster_url = own_picture(e.poster_url);
    app.db.add_to_list(profile, &e)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_from_list(State(app): State<App>, Viewer(profile): Viewer, Query(q): Query<ItemQuery>) -> Result<StatusCode> {
    app.db.remove_from_list(profile, &q.source, &q.item)?;
    Ok(StatusCode::NO_CONTENT)
}

// ---- pictures of local files --------------------------------------------------------------------

#[derive(Deserialize)]
pub struct PictureQuery {
    w: Option<u32>,
}

/// Frame grabs are heavy; two at a time keep the PC responsive while a shelf loads.
static GRABS: Semaphore = Semaphore::const_new(2);

async fn local_picture(app: &App, id: &str, width: u32, artwork: bool, headers: &HeaderMap) -> Result<Response> {
    let item = app.db.local_item(id)?;
    let poster = item.poster_path.as_ref().filter(|_| artwork).map(PathBuf::from);
    let stamp = match &poster {
        Some(p) => tokio::fs::metadata(p).await?.len().to_string(),
        None => item.mtime.to_string(),
    };
    let name = hex_digest(&[id, if poster.is_some() { "art" } else { "still" }, &stamp, &width.to_string()]);
    if let Some(r) = not_modified(headers, &name) {
        return Ok(r);
    }
    let cached = app.cfg.images_dir().join(&name[..2]).join(format!("{name}.jpg"));
    if let Ok(bytes) = tokio::fs::read(&cached).await {
        return jpeg_response(bytes, &name);
    }
    let source = match poster {
        Some(p) => tokio::fs::read(p).await?,
        None => {
            let _permit = GRABS.acquire().await.map_err(|_| AppError::Internal("Shutting down".into()))?;
            let video = PathBuf::from(&item.path);
            let length = ffmpeg::probe_file(app, &video).await?.duration.unwrap_or(0.0);
            // A tenth in is usually past the opening credits.
            ffmpeg::frame(app, &video, (length * 0.1).min(300.0)).await?
        }
    };
    let jpeg = convert(app, source, width).await?;
    write_cache(&cached, &jpeg).await?;
    jpeg_response(jpeg, &name)
}

pub async fn art(State(app): State<App>, Path(id): Path<String>, Query(q): Query<PictureQuery>, headers: HeaderMap) -> Result<Response> {
    local_picture(&app, &id, snap_width(q.w.unwrap_or(360)), true, &headers).await
}

pub async fn still(State(app): State<App>, Path(id): Path<String>, Query(q): Query<PictureQuery>, headers: HeaderMap) -> Result<Response> {
    local_picture(&app, &id, snap_width(q.w.unwrap_or(360)), false, &headers).await
}

/// Serves an extracted subtitle track, reading the video only the first time.
pub async fn embedded_subtitle(app: &App, video: &std::path::Path, index: usize) -> Result<String> {
    let meta = tokio::fs::metadata(video).await?;
    let name = hex_digest(&[&video.to_string_lossy(), &meta.len().to_string(), &index.to_string()]);
    let cached = app.cfg.cache_dir.join("subtitles").join(format!("{name}.vtt"));
    if let Ok(text) = tokio::fs::read_to_string(&cached).await {
        return Ok(text);
    }
    let text = ffmpeg::extract_subtitle(app, video, index).await?;
    write_cache(&cached, text.as_bytes()).await?;
    Ok(text)
}

/// `Content-Disposition` for downloads.
pub fn attachment(name: &str) -> (header::HeaderName, String) {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{safe}.json\""))
}
