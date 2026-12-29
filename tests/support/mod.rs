//! A throw-away Rustflix server, a mock website and small generated videos.

use axum::{
    Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use rustflix::{config::Config, db::Db, media::ffmpeg::command, router, state::App};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::{Path as FsPath, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::{net::TcpListener, sync::OnceCell};

type Log = Arc<Mutex<Vec<String>>>;

pub struct Server {
    pub app: App,
    pub base: String,
    pub site: String,
    log: Log,
    dir: PathBuf,
    keep: bool,
    client: reqwest::Client,
}

impl Drop for Server {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

impl Server {
    pub async fn start() -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("server-{:016x}", rand::random::<u64>()));
        let (site, log) = mock_site().await;
        Self::open(dir, site, log).await
    }

    pub async fn start_with_tools() -> Self {
        let s = Self::start().await;
        s.app.detect_tools().await;
        s
    }

    async fn open(dir: PathBuf, site: String, log: Log) -> Self {
        let cfg = Config { host: "127.0.0.1".into(), port: 0, cache_dir: dir.join("cache"), data_dir: dir.clone(), mdns: false, folders: Vec::new() };
        let db = Db::open(&cfg.db_path()).unwrap();
        let app = App::new(cfg, db).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        app.set_port(addr.port());
        let service = router(&app).into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        Self { app, base: format!("http://{addr}"), site, log, dir, keep: false, client }
    }

    /// A second server on the same database.
    pub async fn restart(mut self) -> Self {
        self.keep = true;
        Self::open(self.dir.clone(), self.site.clone(), self.log.clone()).await
    }

    pub fn request(&self, method: &str, path: &str) -> reqwest::RequestBuilder {
        self.client.request(method.parse().unwrap(), format!("{}{path}", self.base))
    }

    pub async fn get(&self, path: &str) -> reqwest::Response {
        self.request("GET", path).send().await.unwrap()
    }

    pub async fn json(&self, path: &str) -> Value {
        let r = self.get(path).await;
        let status = r.status();
        let body = r.text().await.unwrap();
        assert!(status.is_success(), "{path}: {status} {body}");
        serde_json::from_str(&body).unwrap()
    }

    pub async fn post(&self, path: &str, body: Value) -> reqwest::Response {
        self.request("POST", path).json(&body).send().await.unwrap()
    }

    pub async fn accept_risk(&self) {
        assert_eq!(self.post("/api/connections/accept-risk", json!({})).await.status(), 200);
    }

    /// Saves a connection and returns its source id.
    pub async fn connect(&self, kind: &str, blueprint: &Value) -> String {
        let r = self.post("/api/connections", json!({"kind": kind, "blueprint": blueprint})).await;
        let status = r.status();
        let row: Value = r.json().await.unwrap();
        assert_eq!(status, 200, "{row}");
        format!("conn-{}", row["id"])
    }

    pub fn site_log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn segment_files(&self) -> usize {
        fn count(dir: &FsPath) -> usize {
            let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
            entries.map(|e| if e.path().is_dir() { count(&e.path()) } else { 1 }).sum()
        }
        count(&self.app.cfg.hls_dir())
    }
}

// ---- generated media ----------------------------------------------------------------------------

pub struct Fixtures {
    pub library: PathBuf,
    pub avif: PathBuf,
}

async fn ffmpeg(args: &[&str]) -> bool {
    let Some(exe) = rustflix::media::ffmpeg::find_in_path("ffmpeg") else { return false };
    let out = command(&exe).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).output().await.unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    true
}

/// Made once and reused by later runs. `None` when FFmpeg is not installed.
pub async fn fixtures() -> Option<&'static Fixtures> {
    static MADE: OnceCell<Option<Fixtures>> = OnceCell::const_new();
    MADE.get_or_init(|| async {
        if rustflix::media::ffmpeg::find_in_path("ffmpeg").is_none() {
            eprintln!("skipped: FFmpeg is not installed");
            return None;
        }
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("media-v1");
        let f = Fixtures { library: dir.join("films"), avif: dir.join("p.avif") };
        if !dir.join("done").exists() {
            std::fs::create_dir_all(&f.library).unwrap();
            let p = |x: PathBuf| x.to_string_lossy().into_owned();
            std::fs::write(dir.join("s.srt"), "1\n00:00:01,000 --> 00:00:03,000\nEmbedded line\n").unwrap();
            let picture = "testsrc2=s=640x360:r=24:d=38";
            let sound = "sine=f=440:d=38";
            ffmpeg(&["-f", "lavfi", "-i", picture, "-f", "lavfi", "-i", sound, "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
                "-c:a", "aac", "-ac", "2", "-movflags", "+faststart", &p(f.library.join("Plain Film (2001).mp4"))]).await;
            ffmpeg(&["-f", "lavfi", "-i", picture, "-f", "lavfi", "-i", sound, "-i", &p(dir.join("s.srt")), "-c:v", "libx265", "-preset", "ultrafast",
                "-pix_fmt", "yuv420p10le", "-c:a", "libopus", "-ac", "6", "-c:s", "srt", "-metadata:s:s:0", "language=eng",
                &p(f.library.join("Hard.Film.2002.1080p.mkv"))]).await;
            ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=320x480:d=0.1", "-frames:v", "1", "-c:v", "libsvtav1", &p(f.avif.clone())]).await;
            std::fs::write(dir.join("done"), "").unwrap();
        }
        Some(f)
    })
    .await
    .as_ref()
}

/// Makes the video of the mock website now. Its first visitor would otherwise wait for FFmpeg, unlike on any real site.
pub async fn film_ready() {
    hls_files().await;
}

/// A short H.264 HLS stream encrypted with AES-128, in memory.
async fn hls_files() -> &'static HashMap<String, Vec<u8>> {
    static FILES: OnceCell<HashMap<String, Vec<u8>>> = OnceCell::const_new();
    FILES
        .get_or_init(|| async {
            let mut files = HashMap::from([("key.bin".to_string(), b"0123456789abcdef".to_vec())]);
            let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hls-{:016x}", rand::random::<u64>()));
            std::fs::create_dir_all(&dir).unwrap();
            let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
            std::fs::write(dir.join("key.bin"), &files["key.bin"]).unwrap();
            std::fs::write(dir.join("info"), format!("key.bin\n{}\n00000000000000000000000000000001\n", p("key.bin"))).unwrap();
            let made = ffmpeg(&["-f", "lavfi", "-i", "testsrc2=s=320x180:r=24:d=8", "-f", "lavfi", "-i", "sine=d=8", "-c:v", "libx264", "-g", "48",
                "-pix_fmt", "yuv420p", "-c:a", "aac", "-hls_time", "2", "-hls_list_size", "0", "-hls_playlist_type", "vod", "-hls_key_info_file", &p("info"), "-hls_segment_filename",
                &p("seg%d.ts"), &p("index.m3u8")]).await;
            if made {
                for e in std::fs::read_dir(&dir).unwrap().flatten() {
                    files.insert(e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap());
                }
            } else {
                let list = "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n#EXTINF:2,\nseg0.ts\n#EXT-X-ENDLIST\n";
                files.insert("index.m3u8".into(), list.into());
                files.insert("seg0.ts".into(), vec![0x47; 1880]);
            }
            let _ = std::fs::remove_dir_all(&dir);
            files
        })
        .await
}

/// ffprobe's view of one MPEG-TS segment.
pub async fn probe(segment: &[u8]) -> Value {
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{:016x}.ts", rand::random::<u64>()));
    std::fs::write(&file, segment).unwrap();
    let exe = rustflix::media::ffmpeg::find_in_path("ffprobe").unwrap();
    let out = command(&exe).args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"]).arg(&file).output().await.unwrap();
    let _ = std::fs::remove_file(&file);
    serde_json::from_slice(&out.stdout).unwrap()
}

// ---- the mock website ---------------------------------------------------------------------------

#[derive(Clone)]
struct Site {
    port: u16,
    log: Log,
}

fn film(i: usize) -> String {
    format!(
        r#"<div class="film-card item"><a href="/movie/title-{i}"><img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" data-src="/img/{i}.webp"></a>
           <a class="film-name" href="/movie/title-{i}">Title {i}</a><span class="year">{}</span></div>"#,
        2000 + i % 20
    )
}

fn films(from: usize, to: usize) -> String {
    (from..to).map(film).collect()
}

const HEAD: &str = r#"<html><head><meta property="og:site_name" content="Mock Films"></head><body>
  <header><a href="/"><img src="/logo.png"></a><nav><a href="/movies">Movies</a></nav>
  <form action="/search"><input type="text" name="keyword"></form></header>"#;

fn has_referer(h: &HeaderMap, part: &str) -> bool {
    h.get(header::REFERER).and_then(|v| v.to_str().ok()).is_some_and(|r| r.contains(part))
}

async fn detail(Path((kind, slug)): Path<(String, String)>) -> Html<String> {
    let title = format!("{}{}", slug[..1].to_uppercase(), slug[1..].replace('-', " "));
    // The same year as in the lists.
    let year = slug.strip_prefix("title-").and_then(|i| i.parse::<usize>().ok()).map_or(2020, |i| 2000 + i % 20);
    let mut page = format!(
        r#"<html><head><meta property="og:description" content="What {} is about."></head><body><h1>{title}</h1>
           <a href="/genre/drama">Drama</a><a href="/genre/mystery">Mystery</a>
           <ul><li><span>Premiered:</span> Spring {year}</li><li>Status: <b>Completed</b></li></ul>"#,
        title.to_lowercase()
    );
    if kind == "tv" && !slug.contains("episode") {
        page.push_str(&(1..=3).map(|e| format!(r#"<a href="/tv/{slug}-episode-{e}">Episode {e}</a>"#)).collect::<String>());
    } else {
        page.push_str(r#"<iframe src="/embed/1"></iframe>"#);
    }
    Html(page)
}

async fn embed(h: HeaderMap) -> Response {
    if !has_referer(&h, "/movie/") && !has_referer(&h, "/tv/") {
        return StatusCode::FORBIDDEN.into_response();
    }
    Html(r#"<script>setup({"file":"\/cdn\/master.m3u8?t=1\u0026e=2","tracks":[{"file":"\/subs\/english.srt"}]})</script>"#).into_response()
}

async fn cdn(Path(name): Path<String>, h: HeaderMap) -> Response {
    let cookie_ok = !has_referer(&h, "/frame") || h.get(header::COOKIE).is_some_and(|c| c.to_str().unwrap().contains("pass=1"));
    if !(has_referer(&h, "/embed/") || has_referer(&h, "/frame")) || !cookie_ok {
        return (StatusCode::FORBIDDEN, "wrong referer or cookie").into_response();
    }
    if name == "master.m3u8" {
        return "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=1920x1080,CODECS=\"hvc1.1.6.L120\"\nhevc.m3u8\n\
                #EXT-X-STREAM-INF:BANDWIDTH=300000,RESOLUTION=320x180,CODECS=\"avc1.42c00d,mp4a.40.2\"\nindex.m3u8\n"
            .into_response();
    }
    // The transcoder picks 1080p; both names lead to the same video here.
    let name = if name == "hevc.m3u8" { "index.m3u8" } else { name.as_str() };
    let Some(bytes) = hls_files().await.get(name) else { return StatusCode::NOT_FOUND.into_response() };
    match h.get(header::RANGE).and_then(|r| r.to_str().ok()).and_then(|r| r.strip_prefix("bytes=0-")).and_then(|e| e.parse::<usize>().ok()) {
        Some(end) if end < bytes.len() => {
            let range = format!("bytes 0-{end}/{}", bytes.len());
            (StatusCode::PARTIAL_CONTENT, [(header::CONTENT_RANGE, range)], bytes[..=end].to_vec()).into_response()
        }
        _ => bytes.clone().into_response(),
    }
}

async fn picture() -> Response {
    let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(500, 750, image::Rgb([90, 20, 20])));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::WebP).unwrap();
    ([(header::CONTENT_TYPE, "image/webp")], out.into_inner()).into_response()
}

async fn mock_site() -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let site = Site { port, log: Log::default() };
    let log = site.log.clone();
    let watch = site.log.clone();
    let js = |v: Value| async move { axum::Json(v) };
    let app = Router::new()
        .route("/", get(|| async { Html(format!("{HEAD}<section><h2>Trending now</h2>{}</section><section><h2>New films</h2>{}</section>", films(0, 4), films(4, 8))) }))
        .route("/home", get(|| async {
            let card = |i| format!(r#"<div class="film-card"><a href="/movie/title-{i}"><img src="/img/{i}.webp" alt=""></a><h3>Title {i}</h3></div>"#);
            Html(format!("<html><body>{}</body></html>", (0..8).map(card).collect::<String>()))
        }))
        .route("/welcome", get(|| async { Html("<html><body><h1>Welcome</h1><a href=\"/home\">Enter</a></body></html>") }))
        .route("/movies", get(|Query(q): Query<HashMap<String, usize>>| async move {
            let page = q.get("page").copied().unwrap_or(1);
            Html(format!("{HEAD}{}<a href=\"/movies?page=2\">2</a>", films((page - 1) * 20, page * 20)))
        }))
        .route("/search", get(|Query(q): Query<HashMap<String, String>>| async move {
            if q["keyword"].eq_ignore_ascii_case("star harbor") {
                let list = [("Season 2", 2021), ("", 2019), ("The Movie", 2023), ("Ova", 2020)];
                let card = |(part, year): &(&str, i32)| {
                    let title = format!("Star Harbor {part}").trim().to_string();
                    let slug = title.to_lowercase().replace(' ', "-");
                    format!(r#"<div class="film-card"><a href="/tv/{slug}"><img data-src="/img/1.webp"></a><a class="film-name" href="/tv/{slug}">{title}</a><span class="year">{year}</span></div>"#)
                };
                return Html(format!("{HEAD}{}{}", list.iter().map(card).collect::<String>(), film(3)));
            }
            let n = q["keyword"].rsplit(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0);
            Html(format!("{HEAD}{}", film(n)))
        }))
        .route("/{kind}/{slug}", get(detail))
        .route("/embed/{id}", get(embed))
        // Busy at first, as it happens.
        .route("/busy/player", get(|State(s): State<Site>| async move {
            let first = s.log.lock().unwrap().iter().filter(|l| l.contains("/busy/player")).count() == 1;
            if first { return StatusCode::SERVICE_UNAVAILABLE.into_response(); }
            Html(r#"<script>play("/speed/fast/index.m3u8")</script>"#).into_response()
        }))
        // A page with eight players that take half a second each.
        .route("/many/players", get(|| async { Html((0..8).map(|i| format!(r#"<iframe src="/player/{i}"></iframe>"#)).collect::<String>()) }))
        .route("/player/{id}", get(|Path(id): Path<String>| async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            Html(format!(r#"<script>play("/speed/fast/index.m3u8?{id}")</script>"#))
        }))
        .route("/cdn/{name}", get(cdn))
        .route("/img/{name}", get(picture))
        .route("/subs/{name}", get(|| async { b"1\r\n00:00:01,000 --> 00:00:02,000\r\ncaf\xe9\r\n".to_vec() }))
        // Player in an iframe on another host name; it asks for the video only after a click.
        .route("/scripted/{id}", get(|State(s): State<Site>| async move {
            Html(format!("<h1>Scripted</h1><script>window.open('/popup')</script><iframe allow=\"autoplay\" style=\"width:100%;height:700px\" src=\"http://localhost:{}/frame\"></iframe>", s.port))
        }))
        // Chrome only keeps a cookie from an embedded site when it is marked for that.
        .route("/frame", get(|| async {
            ([(header::SET_COOKIE, "pass=1; Path=/; SameSite=None; Secure")], Html(r#"<body style="margin:0"><div id="p" style="height:690px">play</div><script>
                document.getElementById('p').onclick = function () {
                    window.open('/popup');
                    fetch('/cdn/master.m3u8').then(function () { return fetch('/cdn/index.m3u8'); }).then(function () { return fetch('/subs/english.srt'); });
                };</script>"#))
        }))
        .route("/scripted-list", get(|| async {
            Html(r#"<html><head><title>S</title></head><body><div id="r"></div><script>setTimeout(function () { var h = '', i;
                for (i = 0; i < 9; i++) { h += '<div class="card"><a href="/movie/s-' + i + '"><img src="/img/' + i + '.webp" alt=""><h3>Scripted ' + i + '</h3></a></div>'; }
                document.getElementById('r').innerHTML = h; }, 300);</script></body></html>"#)
        }))
        .route("/catalog-addon/manifest.json", get(move || js(json!({"id": "a", "name": "Catalog", "types": ["movie"], "resources": ["catalog", "meta"],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top"}]}))))
        .route("/catalog-addon/catalog/movie/{id}", get(move || js(json!({"metas": [{"id": "tt001", "type": "movie", "name": "One", "poster": "https://a.example/p.jpg"}]}))))
        .route("/catalog-addon/meta/movie/{id}", get(move || js(json!({"meta": {"id": "tt001", "type": "movie", "name": "One"}}))))
        .route("/stream-addon/manifest.json", get(move || js(json!({"id": "b", "name": "Streams", "types": ["movie"], "idPrefixes": ["tt"], "resources": ["stream"], "catalogs": []}))))
        .route("/stream-addon/stream/movie/{id}", get(|State(s): State<Site>| async move {
            axum::Json(json!({"streams": [{"infoHash": "x"}, {"name": "Direct", "url": format!("http://127.0.0.1:{}/cdn/master.m3u8", s.port)}]}))
        }))
        // Four servers for one title; the name says how each behaves.
        .route("/servers/manifest.json", get(move || js(json!({"id": "c", "name": "Servers", "types": ["movie"], "resources": ["stream"], "catalogs": []}))))
        .route("/servers/stream/movie/{id}", get(|State(s): State<Site>, Path(id): Path<String>| async move {
            let names: &[&str] = match id.trim_end_matches(".json") {
                "subbed" => &["Sub slow", "Sub fast"],
                "mixed" => &["Dub page", "Dub odd", "Sub fast", "Dub slow"],
                _ => &["Sub fast", "Dub dead", "Dub slow", "Dub fast"],
            };
            let url = |n: &str| format!("http://127.0.0.1:{}/speed/{}/index.m3u8", s.port, n.rsplit(' ').next().unwrap());
            axum::Json(json!({"streams": names.iter().map(|n| json!({"name": n, "url": url(n) + "?" + &n[..3]})).collect::<Vec<_>>()}))
        }))
        .route("/speed/{how}/{file}", get(|Path((how, file)): Path<(String, String)>| async move {
            if file == "index.m3u8" {
                return "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\na.ts\n#EXTINF:4,\nb.ts\n#EXT-X-ENDLIST\n".into_response();
            }
            match how.as_str() {
                "dead" => return StatusCode::NOT_FOUND.into_response(),
                "slow" => tokio::time::sleep(std::time::Duration::from_millis(1500)).await,
                "page" => return Html("<html><body>Too many visitors</body></html>").into_response(),
                // Something else in front of the video.
                "odd" => return [b"\x89PNG\r\n\x1a\n".as_slice(), &[0; 100], &[0x47; 200_000]].concat().into_response(),
                _ => {}
            }
            vec![0x47_u8; 200_000].into_response()
        }))
        .route("/list.m3u", get(|| async { "#EXTM3U\n#EXTINF:-1 group-title=\"News\",Channel One\n/cdn/master.m3u8\n" }))
        .route("/anime.m3u", get(|| async { "#EXTM3U\n#EXTINF:-1 group-title=\"Free\",One\n/films/one.webm\n#EXTINF:-1 group-title=\"Free\",Two\n/films/two.mp4\n" }))
        .route("/files.m3u", get(|| async { "#EXTM3U\n#EXTINF:-1,File\n/norange/a.mp4\n" }))
        .route("/norange/a.mp4", get(|| async { (0..1000_u32).map(|i| (i % 256) as u8).collect::<Vec<u8>>() }))
        .layer(axum::middleware::from_fn(move |uri: Uri, req: axum::extract::Request, next: axum::middleware::Next| {
            watch.lock().unwrap().push(uri.to_string());
            next.run(req)
        }))
        .with_state(site);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://127.0.0.1:{port}"), log)
}
