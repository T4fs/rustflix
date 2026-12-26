//! Finding FFmpeg, picking a working H.264 encoder, probing media, and small one-shot conversions.

use crate::{
    error::{AppError, Result},
    proxy::registry::{Kind, Stream, Target},
    state::App,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::{Output, Stdio},
    time::Duration,
};
use tokio::process::Command;

/// H.264 encoders worth trying, the most dependable first. On a phone FFmpeg uses the encoder chip through Android.
pub const ENCODERS: &[&str] = if cfg!(target_os = "android") { &["h264_mediacodec"] } else { &["libx264", "h264_nvenc", "h264_qsv", "h264_amf"] };

/// What was found on this PC at startup (or after the paths were changed in Settings).
#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub ffmpeg_version: Option<String>,
    /// The one of [`ENCODERS`] that is fastest here.
    pub encoder: String,
    /// How many times faster than playback that encoder handles 1080p.
    pub speed: f64,
    /// `-readrate_initial_burst` exists (FFmpeg 6.1+).
    pub readrate: bool,
    /// The `zscale` and `tonemap` filters exist, so HDR can be converted properly.
    pub tonemap: bool,
    pub browser: Option<PathBuf>,
}

/// Looks a program up in `PATH`, like a shell would.
pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&file)).find(|p| p.is_file())
}

pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.kill_on_drop(true).stdin(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

async fn run(program: &Path, args: &[OsString], timeout: Duration) -> Result<Output> {
    let work = command(program).args(args).output();
    match tokio::time::timeout(timeout, work).await {
        Ok(Ok(out)) => Ok(out),
        Ok(Err(e)) => Err(AppError::Internal(format!("Could not start {}: {e}", program.display()))),
        Err(_) => Err(AppError::Upstream("FFmpeg took too long".into())),
    }
}

fn args<const N: usize>(list: [&str; N]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

/// The last thing FFmpeg said, for error messages, without the addresses and memory positions it puts in front.
pub fn tail(stderr: &str) -> String {
    let last = stderr.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("no reason given");
    let last = if last.starts_with('[') { last.split_once("] ").map_or(last, |(_, rest)| rest) } else { last };
    let words = last.split_whitespace().filter(|w| !w.contains("://") && !w.starts_with("file:"));
    words.collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

/// A program named by an environment variable, as the phone app does, or found where such programs usually are.
fn find_tool(name: &str) -> Option<PathBuf> {
    let named = std::env::var_os(format!("RUSTFLIX_{}", name.to_uppercase())).map(PathBuf::from).filter(|p| p.is_file());
    named.or_else(|| find_in_path(name)).or_else(|| installed_by_winget(name))
}

/// Where winget puts FFmpeg. A program that was already running then does not see the changed `PATH`.
#[cfg(windows)]
fn installed_by_winget(name: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\WinGet");
    let file = format!("{name}.exe");
    let link = root.join("Links").join(&file);
    if link.is_file() {
        return Some(link);
    }
    let folders = |dir: &Path| -> Vec<PathBuf> { std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect() };
    let packages = folders(&root.join("Packages")).into_iter().filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains("FFmpeg")));
    packages.flat_map(|p| folders(&p)).map(|p| p.join("bin").join(&file)).find(|p| p.is_file())
}

#[cfg(not(windows))]
fn installed_by_winget(_: &str) -> Option<PathBuf> {
    None
}

impl Tools {
    /// Looks for the programs. What FFmpeg can do is measured later, see [`Tools::measure`].
    pub async fn find(ffmpeg_override: Option<&str>, browser: Option<PathBuf>) -> Self {
        let ffmpeg = ffmpeg_override.map(PathBuf::from).filter(|p| p.is_file()).or_else(|| find_tool("ffmpeg"));
        let mut tools = Self { browser, encoder: ENCODERS[0].into(), ..Self::default() };
        let Some(ffmpeg) = ffmpeg else { return tools };
        let Ok(out) = run(&ffmpeg, &args(["-hide_banner", "-version"]), Duration::from_secs(20)).await else {
            return tools;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        tools.ffmpeg_version = text.split_whitespace().nth(2).map(|v| v.chars().take(24).collect());
        let sibling = ffmpeg.with_file_name(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        tools.ffprobe = if sibling.is_file() { Some(sibling) } else { find_tool("ffprobe") };
        tools.ffmpeg = Some(ffmpeg);
        tools
    }

    pub async fn measure(self) -> Self {
        let mut tools = self;
        let Some(ffmpeg) = tools.ffmpeg.clone() else { return tools };
        let probe = |before: &[&str], source: &str, extra: &[&str]| {
            let mut a = args(["-nostdin", "-hide_banner", "-loglevel", "error"]);
            a.extend(before.iter().map(OsString::from));
            a.extend(["-f", "lavfi", "-i", source].map(OsString::from));
            a.extend(extra.iter().map(OsString::from));
            a.extend(["-f", "null", "-"].map(OsString::from));
            a
        };
        let works = async |a: Vec<OsString>| {
            run(&ffmpeg, &a, Duration::from_secs(20)).await.is_ok_and(|o| o.status.success())
        };
        const TINY: &str = "color=c=black:s=320x180:r=30:d=0.2";
        let readrate = probe(&["-readrate", "2", "-readrate_initial_burst", "5"], TINY, &[]);
        let tonemap = "zscale=t=linear:npl=100,tonemap=hable,zscale=t=bt709:m=bt709:p=bt709,format=yuv420p";
        (tools.readrate, tools.tonemap) = tokio::join!(works(readrate), works(probe(&[], TINY, &["-vf", tonemap])));

        // A hardware encoder that starts is not necessarily fast: on some PCs the CPU wins easily. So measure,
        // one at a time, with two seconds of moving 1080p.
        const SECONDS: f64 = 2.0;
        let mut best = 0.0;
        for &encoder in ENCODERS {
            let pix = if matches!(encoder, "h264_qsv" | "h264_mediacodec") { "nv12" } else { "yuv420p" };
            let mut extra = vec!["-pix_fmt", pix, "-c:v", encoder, "-b:v", "7M"];
            if encoder != "h264_mediacodec" {
                extra.extend(["-profile:v", "high", "-level", "4.1"]);
            }
            if encoder == "libx264" {
                extra.extend(["-preset", "ultrafast", "-x264-params", "cabac=1:8x8dct=1"]);
            }
            let start = std::time::Instant::now();
            if works(probe(&[], "testsrc2=s=1920x1080:r=30:d=2", &extra)).await {
                let speed = SECONDS / start.elapsed().as_secs_f64();
                tracing::debug!("{encoder}: {speed:.1}x");
                if speed > best {
                    best = speed;
                    tools.encoder = encoder.into();
                }
            }
        }
        tools.speed = best;
        tools
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub channels: u32,
    pub default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    /// `None` for live streams.
    pub duration: Option<f64>,
    /// FFmpeg's format name, for example `mov,mp4,m4a,3gp,3g2,mj2` or `matroska,webm`.
    pub format: String,
    pub video_codec: Option<String>,
    pub profile: String,
    pub level: i64,
    pub pix_fmt: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub hdr: bool,
    pub audio: Vec<Track>,
    pub subtitles: Vec<Track>,
}

fn ratio(s: &str) -> f64 {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(a), Ok(b)) if b > 0.0 => a / b,
        _ => 0.0,
    }
}

impl Probe {
    pub fn parse(json: &Value) -> Self {
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
        let format = &json["format"];
        let mut p = Self {
            duration: format["duration"].as_str().and_then(|d| d.parse().ok()).filter(|d: &f64| *d > 0.5),
            format: text(format, "format_name"),
            ..Self::default()
        };
        for s in json["streams"].as_array().into_iter().flatten() {
            let track = || Track {
                codec: text(s, "codec_name"),
                language: s["tags"]["language"].as_str().filter(|l| *l != "und").map(str::to_string),
                title: s["tags"]["title"].as_str().map(str::to_string),
                channels: s["channels"].as_u64().unwrap_or(0) as u32,
                default: s["disposition"]["default"] == 1,
            };
            match s["codec_type"].as_str() {
                // Cover art is a video stream too.
                Some("video") if s["disposition"]["attached_pic"] != 1 && p.video_codec.is_none() => {
                    p.video_codec = Some(text(s, "codec_name"));
                    p.profile = text(s, "profile");
                    p.level = s["level"].as_i64().unwrap_or(0);
                    p.pix_fmt = text(s, "pix_fmt");
                    p.width = s["width"].as_u64().unwrap_or(0) as u32;
                    p.height = s["height"].as_u64().unwrap_or(0) as u32;
                    p.fps = ratio(&text(s, "avg_frame_rate"));
                    p.hdr = matches!(s["color_transfer"].as_str(), Some("smpte2084" | "arib-std-b67"));
                }
                Some("audio") => p.audio.push(track()),
                Some("subtitle") => p.subtitles.push(track()),
                _ => {}
            }
        }
        p
    }

    /// Why the iPad 4 cannot play this as it is; `None` means it can.
    /// `container` is false for HLS, whose segments were already chosen for Safari.
    pub fn ipad_problem(&self, container: bool) -> Option<String> {
        if container && !self.format.contains("mp4") {
            let name = match self.format.split(',').next().unwrap_or("unknown") {
                "matroska" => "MKV".to_string(),
                other => other.to_uppercase(),
            };
            return Some(format!("{name} files do not play on every device"));
        }
        match self.video_codec.as_deref() {
            None => return Some("No video track found".into()),
            Some("h264") => {}
            Some(other) => return Some(format!("{} video does not play on every device", other.to_uppercase())),
        }
        if !self.pix_fmt.is_empty() && !matches!(self.pix_fmt.as_str(), "yuv420p" | "yuvj420p") {
            return Some("10-bit or 4:4:4 video does not play on every device".into());
        }
        if self.width.min(self.height) > 1088 || self.width.max(self.height) > 1920 {
            return Some("The picture is larger than 1080p".into());
        }
        if self.level > 41 {
            return Some(format!("H.264 level {:.1} is above the limit of older devices (4.1)", self.level as f64 / 10.0));
        }
        if self.fps > 31.0 && self.height > 720 {
            return Some("1080p above 30 frames per second is too much for older devices".into());
        }
        // Only the default track matters: it is the one Safari plays.
        let audio = self.audio.iter().find(|t| t.default).or(self.audio.first());
        match audio {
            Some(a) if !matches!(a.codec.as_str(), "aac" | "mp3") => {
                Some(format!("{} sound does not play on every device", a.codec.to_uppercase()))
            }
            Some(a) if a.channels > 2 => Some("Surround sound does not play on every device".into()),
            _ => None,
        }
    }
}

/// The address FFmpeg reads. Remote media always goes through our own proxy on the loopback interface, so
/// upstream headers and the SSRF guard apply, and FFmpeg itself never talks to the Internet.
pub fn input_for(app: &App, stream: &Stream) -> (Vec<OsString>, OsString) {
    let local = format!("http://127.0.0.1:{}/api/proxy", app.port());
    let token = &stream.token;
    let web = |url: String| {
        let mut a = args(["-protocol_whitelist", "http,tcp,crypto,data"]);
        a.extend(args(["-rw_timeout", "30000000"]));
        (a, OsString::from(url))
    };
    match (&stream.target, stream.kind) {
        (Target::File(path) | Target::Embedded { video: path, .. }, _) => {
            let mut input = OsString::from("file:");
            input.push(path);
            (args(["-protocol_whitelist", "file"]), input)
        }
        (Target::Remote(_), Kind::Hls) => web(format!("{local}/hls/{token}/master.m3u8?raw=1")),
        (Target::Remote(_), Kind::Dash) => web(format!("{local}/dash/{token}/manifest.mpd")),
        (Target::Remote(_), _) => web(format!("{local}/media/{token}")),
    }
}

pub fn missing() -> AppError {
    AppError::Unsupported(if cfg!(target_os = "android") {
        "The converter of this app does not run on this phone".into()
    } else {
        "This video has to be converted, and that needs FFmpeg. Settings → Playback shows how to get it.".to_string()
    })
}

async fn probe_stream(app: &App, stream: &Stream) -> Result<Probe> {
    if let Target::File(path) = &stream.target {
        return probe_file(app, path).await;
    }
    let (options, input) = input_for(app, stream);
    run_probe(app, options, input).await
}

/// Probes a local file, remembering the answer until the file changes.
pub async fn probe_file(app: &App, path: &Path) -> Result<Probe> {
    let meta = tokio::fs::metadata(path).await?;
    let stamp = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let key = format!("probe:{}:{}:{stamp}", path.display(), meta.len());
    if let Some(p) = app.cache.get(&key, Duration::from_secs(24 * 3600)) {
        return Ok(p);
    }
    let mut input = OsString::from("file:");
    input.push(path);
    let p = run_probe(app, args(["-protocol_whitelist", "file"]), input).await?;
    app.cache.put(key, &p);
    Ok(p)
}

async fn run_probe(app: &App, options: Vec<OsString>, input: OsString) -> Result<Probe> {
    let ffprobe = app.tools().ffprobe.ok_or_else(missing)?;
    let mut a = args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"]);
    a.extend(options);
    a.push("-i".into());
    a.push(input);
    let out = run(&ffprobe, &a, Duration::from_secs(45)).await?;
    let json: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    if !out.status.success() || !json["streams"].is_array() {
        let reason = tail(&String::from_utf8_lossy(&out.stderr));
        return Err(AppError::Upstream(format!("This video could not be read: {reason}")));
    }
    Ok(Probe::parse(&json))
}

/// Probes once per stream token.
pub async fn probe(app: &App, stream: &Stream) -> Result<Probe> {
    stream.probe.get_or_try_init(|| probe_stream(app, stream)).await.cloned()
}

struct TempFile(PathBuf);

impl TempFile {
    async fn new(app: &App, ext: &str, bytes: &[u8]) -> Result<Self> {
        let dir = app.cfg.cache_dir.join("tmp");
        tokio::fs::create_dir_all(&dir).await?;
        let path = dir.join(format!("{:016x}.{ext}", rand::random::<u64>()));
        tokio::fs::write(&path, bytes).await?;
        Ok(Self(path))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn convert(app: &App, before: &[&str], input: &OsStr, after: &[&str], timeout: u64) -> Result<Vec<u8>> {
    let ffmpeg = app.tools().ffmpeg.ok_or_else(missing)?;
    let mut a = args(["-nostdin", "-hide_banner", "-loglevel", "error", "-protocol_whitelist", "file,pipe"]);
    a.extend(before.iter().map(OsString::from));
    a.push("-i".into());
    a.push(input.to_os_string());
    a.extend(after.iter().map(OsString::from));
    a.push("pipe:1".into());
    let out = run(&ffmpeg, &a, Duration::from_secs(timeout)).await?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(AppError::Unsupported(format!("Conversion failed: {}", tail(&String::from_utf8_lossy(&out.stderr)))));
    }
    Ok(out.stdout)
}

/// AVIF and other pictures the `image` crate cannot read. AVIF needs a seekable input, hence the file.
pub async fn image_to_png(app: &App, bytes: &[u8]) -> Result<Vec<u8>> {
    let file = TempFile::new(app, "img", bytes).await?;
    convert(app, &[], file.0.as_os_str(), &["-frames:v", "1", "-f", "image2pipe", "-c:v", "png"], 20).await
}

pub async fn ass_to_vtt(app: &App, text: &str) -> Result<String> {
    let file = TempFile::new(app, "ass", text.as_bytes()).await?;
    let out = convert(app, &["-f", "ass"], file.0.as_os_str(), &["-f", "webvtt"], 30).await?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Picture-based subtitles (PGS, VobSub) cannot become text.
pub fn is_text_subtitle(codec: &str) -> bool {
    matches!(codec, "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text")
}

/// Extracts the `index`-th subtitle track. The whole file has to be read, so callers cache the result.
pub async fn extract_subtitle(app: &App, video: &Path, index: usize) -> Result<String> {
    let map = format!("0:s:{index}");
    let out = convert(app, &[], video.as_os_str(), &["-map", &map, "-f", "webvtt"], 300).await?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// One frame from `at` seconds, for files without artwork.
pub async fn frame(app: &App, video: &Path, at: f64) -> Result<Vec<u8>> {
    let at = format!("{at:.1}");
    let after = ["-map", "0:V:0", "-frames:v", "1", "-vf", "scale=1280:-2", "-f", "image2pipe", "-c:v", "png"];
    convert(app, &["-ss", &at], video.as_os_str(), &after, 40).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good() -> Probe {
        Probe {
            duration: Some(60.0),
            format: "mov,mp4,m4a,3gp,3g2,mj2".into(),
            video_codec: Some("h264".into()),
            profile: "High".into(),
            level: 40,
            pix_fmt: "yuv420p".into(),
            width: 1920,
            height: 1080,
            fps: 23.976,
            audio: vec![Track { codec: "aac".into(), channels: 2, default: true, ..Track::default() }],
            ..Probe::default()
        }
    }

    #[test]
    fn messages_of_ffmpeg_are_shortened() {
        let said = "[hls @ 000001dcaafd3700] Error when loading first segment 'http://127.0.0.1:8085/api/x/0.ts'\nhttp://127.0.0.1:8085/api/x/master.m3u8?raw=1: Invalid data found when processing input\n\n";
        assert_eq!(tail(said), "Invalid data found when processing input");
        assert_eq!(tail("[h264 @ 0x55d0] no frame!"), "no frame!");
        assert_eq!(tail(""), "no reason given");
    }

    #[test]
    fn compatible_file_plays_directly() {
        assert_eq!(good().ipad_problem(true), None);
        assert_eq!(Probe { format: "hls".into(), ..good() }.ipad_problem(false), None);
    }

    #[test]
    fn incompatible_media_is_explained() {
        let track = |codec: &str, channels| vec![Track { codec: codec.into(), channels, default: true, ..Track::default() }];
        for (p, word) in [
            (Probe { format: "matroska,webm".into(), ..good() }, "MKV"),
            (Probe { video_codec: Some("hevc".into()), ..good() }, "HEVC"),
            (Probe { video_codec: Some("av1".into()), ..good() }, "AV1"),
            (Probe { pix_fmt: "yuv420p10le".into(), ..good() }, "10-bit"),
            (Probe { width: 3840, height: 2160, ..good() }, "1080p"),
            (Probe { level: 51, ..good() }, "5.1"),
            (Probe { fps: 59.94, ..good() }, "30 frames"),
            (Probe { audio: track("opus", 2), ..good() }, "OPUS"),
            (Probe { audio: track("aac", 6), ..good() }, "Surround"),
        ] {
            let why = p.ipad_problem(true).expect(word);
            assert!(why.contains(word), "{why}");
        }
    }

    #[test]
    fn ffprobe_output() {
        let p = Probe::parse(&json!({
            "format": {"duration": "12.5", "format_name": "matroska,webm"},
            "streams": [
                {"codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}},
                {"codec_type": "video", "codec_name": "hevc", "avg_frame_rate": "24000/1001", "width": 1920, "height": 1080,
                 "level": 120, "pix_fmt": "yuv420p10le", "color_transfer": "smpte2084"},
                {"codec_type": "audio", "codec_name": "opus", "channels": 6, "tags": {"language": "jpn"}, "disposition": {"default": 1}},
                {"codec_type": "subtitle", "codec_name": "ass", "tags": {"language": "und", "title": "Signs"}}
            ]
        }));
        assert_eq!(p.video_codec.as_deref(), Some("hevc"));
        assert!((p.fps - 23.976).abs() < 0.001 && p.hdr);
        assert_eq!(p.audio[0].language.as_deref(), Some("jpn"));
        assert_eq!((p.subtitles[0].language.clone(), p.subtitles[0].title.as_deref()), (None, Some("Signs")));
        assert_eq!(Probe::parse(&json!({"format": {}, "streams": []})).duration, None);
    }
}
