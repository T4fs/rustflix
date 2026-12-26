//! On-the-fly H.264/AAC HLS for media the iPad 4 cannot decode.
//!
//! The design follows mensonones/rustyfin (MIT): the playlist lists every segment up front, so Safari can
//! seek anywhere, and FFmpeg is restarted at the requested segment when a seek leaves what it has produced.
//! Live sources without a duration use FFmpeg's own sliding playlist instead.

use super::ffmpeg::{self, Probe, Tools};
use crate::{
    error::{AppError, Result},
    proxy::{image::hex_digest, registry::Stream},
    state::App,
};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{process::Child, sync::Mutex};
use tracing::{info, warn};

pub const SEGMENT_SECS: u32 = 4;
/// A session without requests for this long is stopped and its files are deleted.
pub const IDLE_LIMIT: Duration = Duration::from_secs(45);
/// Stopped sessions stay resumable this long, so a paused film continues where it was.
const REMEMBER: Duration = Duration::from_secs(6 * 3600);
const MAX_RUNNING: usize = 2;
/// The software encoder every FFmpeg for a PC has. The one in the phone app has none, so there nothing is left to try.
const HAS_SOFTWARE: bool = !cfg!(target_os = "android");
/// A session idle for this long gives up its slot when another device needs one.
const EVICT_IDLE: Duration = Duration::from_secs(12);
/// Waiting is cheaper than restarting when the wanted segment is at most this far ahead.
const LOOKAHEAD: u32 = 4;
/// Segments kept behind the playhead for quick rewinding (2 minutes).
const KEEP_BEHIND: u32 = 30;
const SEGMENT_TIMEOUT: Duration = Duration::from_secs(40);

#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    /// 720 or 1080.
    pub max_height: u32,
    pub source_height: u32,
    pub audio_index: usize,
    pub fps: f64,
    pub hdr: bool,
    pub live: bool,
}

struct Job {
    options: Vec<OsString>,
    input: OsString,
    params: Params,
    label: String,
}

struct Run {
    child: Child,
    start: u32,
    dir: PathBuf,
    software: bool,
}

struct Session {
    job: Job,
    client: String,
    dir: PathBuf,
    run: Option<Run>,
    /// Folders of every run, newest first.
    dirs: Vec<PathBuf>,
    runs: u32,
    /// The hardware encoder failed here once; use `libx264` from now on.
    software: bool,
    last_access: Instant,
    last_segment: u32,
    pruned_to: u32,
}

#[derive(Default)]
pub struct Transcoder {
    sessions: Mutex<HashMap<String, Session>>,
}

fn segment_name(n: u32) -> String {
    format!("seg_{n:05}.ts")
}

pub fn parse_segment(name: &str) -> Option<u32> {
    name.strip_prefix("seg_")?.strip_suffix(".ts")?.parse().ok()
}

/// Every segment of the video, so the player knows the full length before anything is encoded.
pub fn vod_playlist(duration: f64, prefix: &str, start_at: Option<f64>) -> String {
    let seg = f64::from(SEGMENT_SECS);
    let count = (duration / seg).ceil().max(1.0) as u32;
    let mut out = String::with_capacity(128 + count as usize * 64);
    out.push_str(&format!(
        "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n",
        SEGMENT_SECS + 1
    ));
    if let Some(at) = start_at.filter(|s| *s > 1.0 && *s < duration - 5.0) {
        out.push_str(&format!("#EXT-X-START:TIME-OFFSET={at:.1}\n"));
    }
    for i in 0..count {
        let len = if i + 1 == count { (duration - seg * f64::from(i)).clamp(0.001, seg) } else { seg };
        out.push_str(&format!("#EXTINF:{len:.3},\n{prefix}{}\n", segment_name(i)));
    }
    out.push_str("#EXT-X-ENDLIST\n");
    out
}

/// Halves 50/60 fps video, because the iPad 4 decodes 1080p only up to 30 fps.
fn output_fps(fps: f64) -> Option<f64> {
    (fps > 31.0).then(|| if fps <= 62.0 { fps / 2.0 } else { 30.0 })
}

/// Decoding above 1080p is worth a GPU; below that, opening one only delays the start.
fn uses_gpu_decoder(p: &Params) -> bool {
    p.source_height > 1088
}

pub fn build_args(tools: &Tools, software: bool, options: &[OsString], input: &OsString, p: &Params, start: u32, dir: &Path) -> Vec<OsString> {
    let encoder = if software { "libx264" } else { tools.encoder.as_str() };
    let mut a: Vec<OsString> = Vec::new();
    let add = |a: &mut Vec<OsString>, list: &[&str]| a.extend(list.iter().map(OsString::from));

    add(&mut a, &["-nostdin", "-hide_banner", "-loglevel", "warning", "-y"]);
    if !software && uses_gpu_decoder(p) && encoder != "h264_mediacodec" {
        add(&mut a, &["-hwaccel", "auto"]);
    }
    if tools.readrate && !p.live {
        // Fast start, then a little faster than playback, so the disk does not fill with an unwatched film.
        add(&mut a, &["-readrate", "1.6", "-readrate_initial_burst", "48"]);
    }
    a.extend(options.iter().cloned());
    let offset = start * SEGMENT_SECS;
    if offset > 0 {
        add(&mut a, &["-ss", &offset.to_string()]);
    }
    a.push("-i".into());
    a.push(input.clone());
    add(&mut a, &["-map", "0:V:0", "-map", &format!("0:a:{}?", p.audio_index)]);
    add(&mut a, &["-sn", "-dn", "-map_metadata", "-1", "-map_chapters", "-1"]);

    let (w, h) = (p.max_height * 16 / 9, p.max_height);
    let mut filters = Vec::new();
    if let Some(fps) = output_fps(p.fps) {
        filters.push(format!("fps={fps:.3}"));
    }
    filters.push(format!("scale=w='min({w},iw)':h='min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"));
    if p.hdr && tools.tonemap {
        filters.push("zscale=t=linear:npl=100,tonemap=hable:desat=0,zscale=p=bt709:t=bt709:m=bt709:r=tv".into());
    }
    let nv12 = matches!(encoder, "h264_qsv" | "h264_mediacodec");
    filters.push(if nv12 { "format=nv12".into() } else { "format=yuv420p".into() });
    add(&mut a, &["-vf", &filters.join(",")]);

    let shown = if p.source_height == 0 { p.max_height } else { p.max_height.min(p.source_height) };
    let (rate, buffer) = match shown {
        0..=480 => ("2M", "4M"),
        481..=720 => ("4M", "8M"),
        _ => ("7M", "14M"),
    };
    add(&mut a, &["-c:v", encoder]);
    if encoder != "h264_mediacodec" {
        add(&mut a, &["-profile:v", "high", "-level", "4.1"]);
    }
    match encoder {
        // Not every phone accepts a profile, and what the chips choose by themselves plays everywhere.
        "h264_mediacodec" => add(&mut a, &["-b:v", rate, "-bitrate_mode", "vbr"]),
        "h264_nvenc" => add(&mut a, &["-preset", "p4", "-rc", "vbr", "-cq", "24", "-b:v", "0", "-forced-idr", "1"]),
        "h264_qsv" => add(&mut a, &["-preset", "veryfast", "-b:v", rate, "-forced_idr", "1"]),
        "h264_amf" => add(&mut a, &["-quality", "speed", "-rc", "vbr_peak", "-b:v", rate, "-forced_idr", "1"]),
        // `ultrafast` switches off what separates High from Baseline; these two bring it back at little cost.
        _ => add(&mut a, &["-pix_fmt", "yuv420p", "-preset", "ultrafast", "-crf", "22", "-x264-params", "cabac=1:8x8dct=1"]),
    }
    if encoder != "h264_mediacodec" {
        add(&mut a, &["-maxrate", rate, "-bufsize", buffer]);
    }
    if nv12 {
        // Quick Sync and phones may ignore forced keyframes; a fixed distance keeps segments aligned.
        let fps = output_fps(p.fps).unwrap_or(if p.fps > 0.0 { p.fps } else { 25.0 });
        add(&mut a, &["-g", &format!("{:.0}", (fps * f64::from(SEGMENT_SECS)).ceil())]);
    }
    add(&mut a, &["-force_key_frames", &format!("expr:gte(t,n_forced*{SEGMENT_SECS})")]);
    add(&mut a, &["-c:a", "aac", "-ac", "2", "-ar", "48000", "-b:a", "128k", "-max_muxing_queue_size", "1024"]);
    if offset > 0 {
        // Segments keep the timeline of the original.
        add(&mut a, &["-output_ts_offset", &offset.to_string()]);
    }
    add(&mut a, &["-f", "hls", "-hls_time", &SEGMENT_SECS.to_string(), "-hls_segment_type", "mpegts"]);
    add(&mut a, &["-start_number", &start.to_string()]);
    if p.live {
        add(&mut a, &["-hls_list_size", "10", "-hls_delete_threshold", "5"]);
        add(&mut a, &["-hls_flags", "independent_segments+temp_file+delete_segments+omit_endlist"]);
    } else {
        add(&mut a, &["-hls_list_size", "0", "-hls_flags", "independent_segments+temp_file"]);
    }
    a.push("-hls_segment_filename".into());
    a.push(dir.join("seg_%05d.ts").into());
    a.push(dir.join("main.m3u8").into());
    a
}

/// Kills FFmpeg, waits for it (Windows keeps its files locked until then) and deletes the folder.
fn dispose(run: Option<Run>, dir: Option<PathBuf>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        if let Some(mut run) = run {
            let _ = run.child.kill().await;
        }
        if let Some(dir) = dir {
            for _ in 0..20 {
                match tokio::fs::remove_dir_all(&dir).await {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    _ => return,
                }
            }
            warn!("Could not delete {}", dir.display());
        }
    })
}

impl Session {
    fn find(&self, n: u32) -> Option<PathBuf> {
        let name = segment_name(n);
        self.dirs.iter().map(|d| d.join(&name)).find(|p| p.is_file())
    }

    fn launch(&mut self, tools: &Tools, start: u32) -> Result<()> {
        let ffmpeg = tools.ffmpeg.as_deref().ok_or_else(ffmpeg::missing)?;
        dispose(self.run.take(), None);
        self.runs += 1;
        let dir = self.dir.join(format!("r{}", self.runs));
        std::fs::create_dir_all(&dir)?;
        let software = HAS_SOFTWARE && (self.software || (tools.encoder == "libx264" && !uses_gpu_decoder(&self.job.params)));
        let args = build_args(tools, software, &self.job.options, &self.job.input, &self.job.params, start, &dir);
        let log = std::fs::File::create(dir.join("ffmpeg.log"))?;
        let child = ffmpeg::command(ffmpeg)
            .args(args)
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .map_err(|e| AppError::Internal(format!("Could not start FFmpeg: {e}")))?;
        let encoder = if software { "libx264" } else { &tools.encoder };
        info!("Transcoding {} from segment {start} with {encoder}", self.job.label);
        self.dirs.insert(0, dir.clone());
        self.pruned_to = self.pruned_to.min(start);
        self.run = Some(Run { child, start, dir, software: software || !HAS_SOFTWARE });
        Ok(())
    }

    /// `None` while running, otherwise whether FFmpeg finished without an error.
    fn finished(&mut self) -> Option<bool> {
        match self.run.as_mut()?.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => Some(status.success()),
            Err(_) => Some(false),
        }
    }

    fn failure(&self) -> AppError {
        let log = self.run.as_ref().and_then(|r| std::fs::read_to_string(r.dir.join("ffmpeg.log")).ok());
        AppError::Upstream(format!("Transcoding failed: {}", ffmpeg::tail(&log.unwrap_or_default())))
    }

    fn stop(&mut self) -> tokio::task::JoinHandle<()> {
        self.dirs.clear();
        self.pruned_to = 0;
        let old = self.dir.clone();
        // A new folder name, so a resumed session never meets the one being deleted.
        self.dir = old.with_file_name(format!("{}-{:08x}", self.client_key(), rand::random::<u32>()));
        dispose(self.run.take(), Some(old))
    }

    fn client_key(&self) -> String {
        hex_digest(&[&self.client, &self.job.label])[..12].to_string()
    }

    fn prune(&mut self) {
        let keep_from = self.last_segment.saturating_sub(KEEP_BEHIND);
        for n in self.pruned_to..keep_from {
            let name = segment_name(n);
            for d in &self.dirs {
                let _ = std::fs::remove_file(d.join(&name));
            }
        }
        self.pruned_to = self.pruned_to.max(keep_from);
    }
}

/// Makes sure one more FFmpeg may run, taking the slot of a session nobody is watching if needed.
fn free_slot(map: &mut HashMap<String, Session>, wanted: &str) -> Result<()> {
    let mut running: Vec<(String, Duration)> = Vec::new();
    for (k, s) in map.iter_mut() {
        if k != wanted && s.run.is_some() && s.finished().is_none() {
            running.push((k.clone(), s.last_access.elapsed()));
        }
    }
    if running.len() < MAX_RUNNING {
        return Ok(());
    }
    let victim = running.into_iter().filter(|(_, idle)| *idle > EVICT_IDLE).max_by_key(|(_, idle)| *idle);
    match victim.and_then(|(k, _)| map.get_mut(&k)) {
        Some(s) => {
            s.stop();
            Ok(())
        }
        None => Err(AppError::Busy(format!("The {} is already converting two videos. Stop one and try again.", crate::MACHINE))),
    }
}

impl Transcoder {
    /// Opens (or re-reads) a session and returns its playlist. One device watches one thing at a time, so its
    /// other sessions are closed.
    pub async fn playlist(
        &self,
        app: &App,
        stream: &Stream,
        client: &str,
        audio_index: usize,
        start_at: Option<f64>,
    ) -> Result<String> {
        let tools = app.tools();
        if tools.ffmpeg.is_none() {
            return Err(ffmpeg::missing());
        }
        let probe: Probe = ffmpeg::probe(app, stream).await?;
        if probe.video_codec.is_none() {
            return Err(AppError::Unsupported("There is no video track to convert".into()));
        }
        let params = Params {
            max_height: app.transcode_height(),
            source_height: probe.height,
            audio_index,
            fps: probe.fps,
            hdr: probe.hdr,
            live: probe.duration.is_none(),
        };
        let key = hex_digest(&[&stream.token, client, &audio_index.to_string(), &params.max_height.to_string()]);
        let mut map = self.sessions.lock().await;
        let stale: Vec<String> =
            map.iter().filter(|(k, s)| **k != key && s.client == client).map(|(k, _)| k.clone()).collect();
        for mut s in stale.iter().filter_map(|k| map.remove(k)) {
            s.stop();
        }
        if !map.contains_key(&key) {
            let (options, input) = ffmpeg::input_for(app, stream);
            let label = format!("{:?} stream {}", stream.kind, &stream.token[..6]);
            let session = Session {
                job: Job { options, input, params: params.clone(), label },
                client: client.to_string(),
                dir: app.cfg.hls_dir().join(&key),
                run: None,
                dirs: Vec::new(),
                runs: 0,
                software: false,
                last_access: Instant::now(),
                last_segment: 0,
                pruned_to: 0,
            };
            map.insert(key.clone(), session);
        }
        let prefix = format!("/api/transcode/s/{key}/");
        if let Some(duration) = probe.duration {
            let first = start_at.map_or(0, |t| (t / f64::from(SEGMENT_SECS)) as u32);
            if map.get(&key).is_some_and(|s| s.run.is_none()) {
                free_slot(&mut map, &key)?;
                if let Some(s) = map.get_mut(&key) {
                    s.last_segment = first;
                    s.launch(&tools, first)?;
                }
            }
            return Ok(vod_playlist(duration, &prefix, start_at));
        }
        drop(map);
        self.live_playlist(&tools, &key, &prefix).await
    }

    async fn live_playlist(&self, tools: &Tools, key: &str, prefix: &str) -> Result<String> {
        let deadline = Instant::now() + SEGMENT_TIMEOUT;
        loop {
            {
                let mut map = self.sessions.lock().await;
                let ended = map.get_mut(key).ok_or_else(gone)?.finished();
                let s = map.get_mut(key).ok_or_else(gone)?;
                s.last_access = Instant::now();
                if s.run.is_none() {
                    free_slot(&mut map, key)?;
                    map.get_mut(key).ok_or_else(gone)?.launch(tools, 0)?;
                } else if let Some(run) = &s.run {
                    if let Ok(text) = std::fs::read_to_string(run.dir.join("main.m3u8"))
                        && text.contains("#EXTINF")
                    {
                        let line = |l: &str| if l.starts_with("seg_") { format!("{prefix}{l}\n") } else { format!("{l}\n") };
                        return Ok(text.lines().map(line).collect());
                    }
                    if ended.is_some() {
                        if run.software {
                            return Err(s.failure());
                        }
                        s.software = true;
                        s.launch(tools, 0)?;
                    }
                }
            }
            if Instant::now() > deadline {
                return Err(AppError::Upstream("The live stream did not start in time".into()));
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Path of one finished segment, (re)starting FFmpeg when the request is out of its reach.
    pub async fn segment(&self, app: &App, key: &str, n: u32) -> Result<PathBuf> {
        let tools = app.tools();
        let deadline = Instant::now() + SEGMENT_TIMEOUT;
        loop {
            {
                let mut map = self.sessions.lock().await;
                let s = map.get_mut(key).ok_or_else(gone)?;
                s.last_access = Instant::now();
                s.last_segment = n;
                if let Some(path) = s.find(n) {
                    return Ok(path);
                }
                let ended = s.finished();
                let restart = match &s.run {
                    None => true,
                    Some(_) if s.job.params.live => return Err(gone()),
                    Some(run) => match ended {
                        None => {
                            let near = n <= run.start + LOOKAHEAD || s.find(n - LOOKAHEAD).is_some();
                            n < run.start || !near
                        }
                        // It ran to the end of the video starting right here and still made no such segment.
                        Some(true) if run.start == n => return Err(AppError::NotFound("Past the end of the video".into())),
                        Some(true) => true,
                        Some(false) if run.software => return Err(s.failure()),
                        Some(false) => {
                            warn!("{} failed; switching this video to libx264. {}", tools.encoder, s.failure());
                            s.software = true;
                            true
                        }
                    },
                };
                if restart {
                    free_slot(&mut map, key)?;
                    map.get_mut(key).ok_or_else(gone)?.launch(&tools, n)?;
                }
            }
            if Instant::now() > deadline {
                return Err(AppError::Upstream(format!("The {} could not convert this part in time", crate::MACHINE)));
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    }

    pub async fn stop_client(&self, client: &str) {
        let mut map = self.sessions.lock().await;
        for s in map.values_mut().filter(|s| s.client == client && s.run.is_some()) {
            s.stop();
        }
    }

    /// Stops sessions idle for longer than `limit` and trims segments far behind the playhead.
    pub async fn reap(&self, limit: Duration) {
        let mut map = self.sessions.lock().await;
        for s in map.values_mut().filter(|s| !s.dirs.is_empty()) {
            if s.last_access.elapsed() > limit {
                info!("Stopping idle transcode of {}", s.job.label);
                s.stop();
            } else if !s.job.params.live {
                s.prune();
            }
        }
        map.retain(|_, s| s.last_access.elapsed() < REMEMBER);
    }

    pub async fn running(&self) -> usize {
        let mut map = self.sessions.lock().await;
        map.values_mut().filter_map(|s| s.run.is_some().then(|| s.finished())).filter(Option::is_none).count()
    }

    /// Waits until every FFmpeg is gone and its files are deleted.
    pub async fn shutdown(&self) {
        let all: Vec<Session> = self.sessions.lock().await.drain().map(|(_, s)| s).collect();
        futures::future::join_all(all.into_iter().map(|mut s| s.stop())).await;
    }
}

fn gone() -> AppError {
    AppError::NotFound("This playback session has ended; press play again".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Params {
        Params { max_height: 720, source_height: 1080, audio_index: 1, fps: 59.94, hdr: false, live: false }
    }

    fn joined(tools: &Tools, software: bool, p: &Params, start: u32) -> String {
        build_args(tools, software, &["-protocol_whitelist".into(), "file".into()], &"file:/v/a.mkv".into(), p, start, Path::new("/tmp/x"))
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn output_matches_the_ipad_limits() {
        let tools = Tools { encoder: "libx264".into(), readrate: true, ..Tools::default() };
        let a = joined(&tools, false, &params(), 0);
        for part in [
            "-c:v libx264 -profile:v high -level 4.1 -pix_fmt yuv420p -preset ultrafast",
            "-c:a aac -ac 2 -ar 48000 -b:a 128k",
            "-map 0:V:0 -map 0:a:1?",
            "fps=29.970",
            "-protocol_whitelist file -i file:/v/a.mkv",
            "-readrate 1.6",
        ] {
            assert!(a.contains(part), "{part} missing in {a}");
        }
        assert!(!a.contains("-ss "));
        assert!(!a.contains("-hwaccel"));
    }

    #[test]
    fn phones_encode_with_their_chip() {
        let tools = Tools { encoder: "h264_mediacodec".into(), ..Tools::default() };
        let a = joined(&tools, false, &Params { source_height: 2160, ..params() }, 3);
        assert!(a.contains("format=nv12 -c:v h264_mediacodec -b:v 4M -bitrate_mode vbr -g 120"), "{a}");
        assert!(!a.contains("-profile:v") && !a.contains("-hwaccel") && !a.contains("libx264") && !a.contains("-maxrate"), "{a}");
    }

    #[test]
    fn hardware_encoder_with_software_fallback_and_seek() {
        let tools = Tools { encoder: "h264_nvenc".into(), ..Tools::default() };
        let a = joined(&tools, false, &params(), 25);
        assert!(a.contains("-ss 100 -i") && a.contains("-output_ts_offset 100") && a.contains("-start_number 25"));
        assert!(a.contains("-c:v h264_nvenc") && a.contains("-maxrate 4M") && !a.contains("-readrate"));
        assert!(!a.contains("-hwaccel"));
        let uhd = Params { source_height: 2160, ..params() };
        assert!(joined(&tools, false, &uhd, 0).contains("-hwaccel auto"));
        assert!(!joined(&tools, true, &uhd, 0).contains("-hwaccel"));
        assert!(joined(&tools, true, &params(), 25).contains("-c:v libx264"));
    }

    #[test]
    fn playlist_covers_the_whole_video() {
        let p = vod_playlist(10.5, "/s/", Some(5.0));
        assert_eq!(p.matches("#EXTINF").count(), 3);
        assert!(p.contains("#EXTINF:4.000,\n/s/seg_00000.ts\n"));
        assert!(p.contains("#EXTINF:2.500,\n/s/seg_00002.ts\n#EXT-X-ENDLIST"));
        assert!(p.contains("#EXT-X-START:TIME-OFFSET=5.0"));
        assert!(!vod_playlist(10.5, "/s/", Some(9.0)).contains("EXT-X-START"));
        assert_eq!(parse_segment("seg_00012.ts"), Some(12));
        assert_eq!(parse_segment("../seg_1.ts"), None);
    }
}
