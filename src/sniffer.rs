//! Headless stream sniffer: opens a watch page in the browser already installed on this PC and notes which
//! media addresses its player asks for, together with the headers it sends.
//!
//! It loads the page like a visitor would, with ads and pop-ups blocked. It does not hide that it is automated
//! and does not solve browser checks; sites that show one are reported as not connectable.

use crate::{
    error::{AppError, Result},
    media::ffmpeg::find_in_path,
    providers::{ResolvedStream, SubtitleTrack},
    state::App,
};
use std::path::PathBuf;
use tokio::sync::Semaphore;
use url::Url;

/// Two tabs at most, to protect the PC's memory.
const MAX_TABS: usize = 2;

pub struct Sniffer {
    #[cfg_attr(not(feature = "sniffer"), allow(dead_code))]
    slots: Semaphore,
}

impl Default for Sniffer {
    fn default() -> Self {
        Self { slots: Semaphore::new(MAX_TABS) }
    }
}

#[derive(Debug, Default)]
pub struct Sniffed {
    pub streams: Vec<ResolvedStream>,
    pub subtitles: Vec<SubtitleTrack>,
}

/// Known advertising, tracking and pop-up hosts; blocked together with their subdomains.
pub const BLOCKED_HOSTS: &[&str] = &[
    "doubleclick.net", "googlesyndication.com", "googletagmanager.com", "google-analytics.com", "googleadservices.com",
    "adservice.google.com", "amazon-adsystem.com", "adnxs.com", "adsrvr.org", "criteo.com", "criteo.net", "taboola.com",
    "outbrain.com", "pubmatic.com", "rubiconproject.com", "openx.net", "casalemedia.com", "scorecardresearch.com",
    "quantserve.com", "hotjar.com", "mc.yandex.ru", "popads.net", "popcash.net", "propellerads.com", "propellerclick.com",
    "onclickads.net", "onclkds.com", "adsterra.com", "adsterratech.com", "hilltopads.net", "exoclick.com", "exosrv.com",
    "exdynsrv.com", "juicyads.com", "trafficjunky.net", "trafficstars.com", "tsyndicate.com", "clickadu.com",
    "clickaine.com", "mgid.com", "revcontent.com", "adcash.com", "bidvertiser.com", "revenuehits.com", "monetag.com",
    "a-ads.com", "ad-maven.com", "admaven.com", "galaksion.com", "pushwoosh.com", "onesignal.com", "push.house",
    "highperformanceformat.com", "effectivegatecpm.com", "profitablegatecpm.com", "histats.com", "statcounter.com",
];

pub fn is_blocked_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    BLOCKED_HOSTS.iter().any(|b| host == *b || host.strip_suffix(b).is_some_and(|h| h.ends_with('.')))
}

/// Why a page that only works in a real browser cannot be read.
pub fn no_browser(what: &str) -> String {
    if cfg!(feature = "sniffer") {
        format!("{what} Rustflix can open it in Chrome, Edge or Brave, but none was found. Settings → Playback has a field for the path.")
    } else {
        format!("{what} Only Rustflix on a PC can open such pages, because it borrows the browser there.")
    }
}

/// Finds Edge, Chrome, Brave or Chromium. `chosen` is the path from Settings.
pub fn find_browser(chosen: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = chosen.map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    #[cfg(windows)]
    {
        let roots = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].map(std::env::var_os);
        let apps = [
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            r"Chromium\Application\chrome.exe",
        ];
        for app in apps {
            for root in roots.iter().flatten() {
                let path = PathBuf::from(root).join(app);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    for app in ["Google Chrome", "Microsoft Edge", "Brave Browser", "Chromium"] {
        let path = PathBuf::from(format!("/Applications/{app}.app/Contents/MacOS/{app}"));
        if path.is_file() {
            return Some(path);
        }
    }
    ["google-chrome-stable", "google-chrome", "chromium", "chromium-browser", "microsoft-edge", "brave-browser", "chrome", "msedge"]
        .iter()
        .find_map(|n| find_in_path(n))
}

#[cfg(not(feature = "sniffer"))]
impl Sniffer {
    pub async fn sniff(&self, _: &App, _: &Url, _: Option<&str>, _: bool) -> Result<Sniffed> {
        Err(AppError::Unsupported(no_browser("This page loads its video with JavaScript.")))
    }

    pub async fn render(&self, _: &App, _: &Url, _: Option<&str>, _: bool) -> Result<(String, Url)> {
        Err(AppError::Unsupported(no_browser("This page builds its lists with JavaScript.")))
    }
}

#[cfg(feature = "sniffer")]
mod headless {
    use super::{AppError, ResolvedStream, Result, Sniffed, Sniffer, App, Url, is_blocked_host, no_browser};
    use crate::{
        net::check_url,
        providers::{Location, StreamKind, kind_from_url, site::{quality_label, subtitle_track}},
        proxy::fetch::clean_headers,
    };
    use chromiumoxide::{
        Page,
        browser::{Browser, BrowserConfig},
        cdp::browser_protocol::{
            fetch::{ContinueRequestParams, EventRequestPaused, FailRequestParams},
            input::{DispatchMouseEventParams, DispatchMouseEventType, MouseButton},
            network::{
                ErrorReason, EventRequestWillBeSent, EventRequestWillBeSentExtraInfo, EventResponseReceived,
                GetCookiesParams, SetUserAgentOverrideParams,
            },
        },
    };
    use futures::StreamExt;
    use std::{
        collections::HashMap,
        path::PathBuf,
        sync::{Arc, Mutex, PoisonError},
        time::{Duration, Instant},
    };
    use tracing::{debug, info};

    /// Strict limit for one page, from navigation to capture.
    const TIMEOUT: Duration = Duration::from_secs(15);
    /// After the first hit, subtitles and further qualities follow. So wait at least this long, and on a busy PC until the
    /// page has been quiet for a moment.
    const SETTLE: Duration = Duration::from_millis(1500);
    const QUIET: Duration = Duration::from_millis(900);
    const SETTLE_LIMIT: Duration = Duration::from_millis(4500);

    struct Hit {
        url: String,
        kind: StreamKind,
        headers: Vec<(String, String)>,
        request_id: String,
    }

    #[derive(Default)]
    struct Captured {
        media: Vec<Hit>,
        subtitles: Vec<String>,
        first_at: Option<Instant>,
        /// The last request of any kind.
        busy_at: Option<Instant>,
        /// Headers per request, for responses recognised by their content type.
        requests: Vec<(String, Vec<(String, String)>)>,
        /// Wire headers (such as `Origin`) emitted by `Network.requestWillBeSentExtraInfo`.
        extra_headers: HashMap<String, Vec<(String, String)>>,
    }

    type Shared = Arc<Mutex<Captured>>;

    fn lock(c: &Shared) -> std::sync::MutexGuard<'_, Captured> {
        c.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_subtitle(url: &str) -> bool {
        let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
        (path.ends_with(".vtt") || path.ends_with(".srt")) && !path.contains("thumb") && !path.contains("sprite") && !path.contains("storyboard")
    }

    /// A video file or playlist, not one of its segments.
    fn media_kind(url: &str) -> Option<StreamKind> {
        let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
        match kind_from_url(url)? {
            StreamKind::File if !(path.ends_with(".mp4") || path.ends_with(".m4v")) => None,
            // fMP4 pieces of an adaptive stream.
            StreamKind::File if path.contains("init") || path.contains("seg-") || path.contains("frag") => None,
            k => Some(k),
        }
    }

    impl Captured {
        fn add(&mut self, url: &str, kind: StreamKind, headers: Vec<(String, String)>, request_id: String) {
            if !self.media.iter().any(|h| h.url == url) {
                self.first_at.get_or_insert_with(Instant::now);
                self.media.push(Hit { url: url.to_string(), kind, headers, request_id });
            }
        }
    }

    fn header_pairs(value: &serde_json::Value) -> Vec<(String, String)> {
        clean_headers(value.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))))
    }

    fn browser_error(e: impl std::fmt::Display) -> AppError {
        AppError::Upstream(format!("Headless browser: {e}"))
    }

    struct Session {
        browser: Browser,
        page: Page,
        profile: PathBuf,
        tasks: Vec<tokio::task::JoinHandle<()>>,
    }

    impl Session {
        /// Starts a browser with an empty throw-away profile and a tab that blocks ads, pop-ups and (unless
        /// the connection allows it) the home network.
        async fn open(app: &App, user_agent: Option<&str>, allow_private: bool) -> Result<Self> {
            let exe = app.tools().browser.ok_or_else(|| {
                AppError::Unsupported(no_browser("This page needs a browser."))
            })?;
            let profile = app.cfg.browser_dir().join(format!("{:016x}", rand::random::<u64>()));
            std::fs::create_dir_all(&profile)?;
            let profile = std::path::absolute(&profile)?;
            let config = BrowserConfig::builder()
                .chrome_executable(exe)
                .user_data_dir(&profile)
                .new_headless_mode()
                .window_size(1280, 720)
                .launch_timeout(Duration::from_secs(20))
                .request_timeout(Duration::from_secs(20))
                .enable_request_intercept()
                .args([
                    "mute-audio",
                    "no-first-run",
                    "block-new-web-contents",
                    "disable-extensions",
                    "disable-sync",
                    // Players in iframes from other sites report to the same tab.
                    "disable-site-isolation-trials",
                ])
                .arg(("disable-features", "IsolateOrigins,site-per-process,Translate,MediaRouter"))
                .arg(("autoplay-policy", "no-user-gesture-required"))
                .build()
                .map_err(browser_error)?;
            let (browser, mut handler) = Browser::launch(config).await.map_err(browser_error)?;
            let mut tasks = vec![tokio::spawn(async move { while handler.next().await.is_some() {} })];
            let page = browser.new_page("about:blank").await.map_err(browser_error)?;
            let agent = match user_agent {
                Some(ua) => Some(ua.to_string()),
                None => browser.user_agent().await.ok(),
            };
            if let Some(ua) = agent {
                page.execute(SetUserAgentOverrideParams::new(ua)).await.map_err(browser_error)?;
            }
            let _ = page.evaluate_on_new_document("window.open=function(){return null};".to_string()).await;

            let mut paused = page.event_listener::<EventRequestPaused>().await.map_err(browser_error)?;
            let tab = page.clone();
            tasks.push(tokio::spawn(async move {
                while let Some(e) = paused.next().await {
                    let url = Url::parse(&e.request.url).ok();
                    let refused = url.as_ref().is_some_and(|u| {
                        matches!(u.scheme(), "http" | "https")
                            && (u.host_str().is_some_and(is_blocked_host) || check_url(u, allow_private).is_err())
                    });
                    let id = e.request_id.clone();
                    let done = if refused {
                        tab.execute(FailRequestParams::new(id, ErrorReason::BlockedByClient)).await.map(|_| ())
                    } else {
                        tab.execute(ContinueRequestParams::new(id)).await.map(|_| ())
                    };
                    if let Err(e) = done {
                        debug!("interception: {e}");
                    }
                }
            }));
            Ok(Self { browser, page, profile, tasks })
        }

        async fn close(mut self) {
            if tokio::time::timeout(Duration::from_secs(3), self.browser.close()).await.is_err() {
                debug!("browser did not close in time");
            }
            if tokio::time::timeout(Duration::from_secs(3), self.browser.wait()).await.is_err() {
                let _ = self.browser.kill().await;
            }
            for t in self.tasks {
                t.abort();
            }
            let profile = self.profile;
            tokio::spawn(async move {
                for _ in 0..10 {
                    if tokio::fs::remove_dir_all(&profile).await.is_ok() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            });
        }
    }

    /// Presses play the way a visitor would: `<video>` elements, then usual play buttons.
    const PLAY: &str = r#"(function(){
        var i, v = document.querySelectorAll('video');
        for (i = 0; i < v.length; i++) { try { v[i].muted = true; v[i].play(); } catch (e) {} }
        var b = document.querySelector('.vjs-big-play-button, .jw-icon-display, .plyr__control--overlaid, .play-button, .btn-play, [aria-label="Play"], [class*="play-btn"], [id*="play-btn"]');
        if (b) { b.click(); }
        return v.length;
    })()"#;

    async fn click_center(page: &Page) {
        for kind in [DispatchMouseEventType::MousePressed, DispatchMouseEventType::MouseReleased] {
            let event = DispatchMouseEventParams::builder().r#type(kind).x(640.0).y(360.0).button(MouseButton::Left).click_count(1);
            if let Ok(event) = event.build() {
                let _ = page.execute(event).await;
            }
        }
    }

    impl Sniffer {
        /// Opens `url` and returns the media addresses its player requested within 15 seconds.
        pub async fn sniff(&self, app: &App, url: &Url, user_agent: Option<&str>, allow_private: bool) -> Result<Sniffed> {
            check_url(url, allow_private)?;
            let _slot = self.slots.acquire().await.map_err(|_| AppError::Internal("Shutting down".into()))?;
            let session = Session::open(app, user_agent, allow_private).await?;
            let result = Self::watch(&session.page, url).await;
            session.close().await;
            result
        }

        async fn watch(page: &Page, url: &Url) -> Result<Sniffed> {
            let captured: Shared = Shared::default();
            let mut requests = page.event_listener::<EventRequestWillBeSent>().await.map_err(browser_error)?;
            let mut extra = page.event_listener::<EventRequestWillBeSentExtraInfo>().await.map_err(browser_error)?;
            let mut responses = page.event_listener::<EventResponseReceived>().await.map_err(browser_error)?;
            let c = captured.clone();
            let on_request = tokio::spawn(async move {
                while let Some(e) = requests.next().await {
                    let url = &e.request.url;
                    let headers = header_pairs(e.request.headers.inner());
                    let req_id = e.request_id.inner().clone();
                    let mut c = lock(&c);
                    c.busy_at = Some(Instant::now());
                    if let Some(kind) = media_kind(url) {
                        c.add(url, kind, headers, req_id);
                    } else if is_subtitle(url) {
                        if !c.subtitles.contains(url) {
                            c.subtitles.push(url.clone());
                        }
                    } else if c.requests.len() < 2000 {
                        c.requests.push((url.clone(), headers));
                    }
                }
            });
            let c = captured.clone();
            let on_extra = tokio::spawn(async move {
                while let Some(e) = extra.next().await {
                    let headers = header_pairs(e.headers.inner());
                    if !headers.is_empty() {
                        lock(&c).extra_headers.insert(e.request_id.inner().clone(), headers);
                    }
                }
            });
            let c = captured.clone();
            let on_response = tokio::spawn(async move {
                while let Some(e) = responses.next().await {
                    let mime = e.response.mime_type.to_lowercase();
                    let kind = if mime.contains("mpegurl") {
                        StreamKind::Hls
                    } else if mime.contains("dash+xml") {
                        StreamKind::Dash
                    } else {
                        continue;
                    };
                    let url = &e.response.url;
                    let req_id = e.request_id.inner().clone();
                    let mut c = lock(&c);
                    let headers = c.requests.iter().find(|(u, _)| u == url).map(|(_, h)| h.clone()).unwrap_or_default();
                    c.add(url, kind, headers, req_id);
                }
            });

            let start = Instant::now();
            let tab = page.clone();
            let target = url.to_string();
            // `goto` waits for the page to load, which players may delay for a long time.
            let navigation = tokio::spawn(async move { tab.goto(target).await.map(|_| ()).map_err(browser_error) });
            let mut nudged = 0;
            loop {
                tokio::time::sleep(Duration::from_millis(150)).await;
                let (first, busy) = {
                    let c = lock(&captured);
                    (c.first_at, c.busy_at)
                };
                let quiet = busy.is_none_or(|t| t.elapsed() > QUIET);
                let settled = first.is_some_and(|t| t.elapsed() > SETTLE_LIMIT || (t.elapsed() > SETTLE && quiet));
                if settled || start.elapsed() > TIMEOUT {
                    break;
                }
                if first.is_none() && start.elapsed() > Duration::from_secs(3 + 3 * nudged) {
                    nudged += 1;
                    let _ = tokio::time::timeout(Duration::from_secs(2), page.evaluate(PLAY)).await;
                    click_center(page).await;
                }
            }
            let load_error = if navigation.is_finished() { navigation.await.ok().and_then(std::result::Result::err) } else { None };
            let (media, subtitles, mut extra_headers) = {
                let mut c = lock(&captured);
                (std::mem::take(&mut c.media), std::mem::take(&mut c.subtitles), std::mem::take(&mut c.extra_headers))
            };
            on_request.abort();
            on_extra.abort();
            on_response.abort();
            if media.is_empty() {
                return Err(match load_error {
                    Some(e) => e,
                    None => AppError::Upstream("The page opened, but its player did not request any video within 15 seconds".into()),
                });
            }
            info!("Sniffer found {} stream(s) in {:.1} s", media.len(), start.elapsed().as_secs_f32());

            let mut streams: Vec<ResolvedStream> = Vec::new();
            for hit in media {
                let mut headers = hit.headers;
                if let Some(extra) = extra_headers.remove(&hit.request_id) {
                    headers.extend(extra);
                }
                // Cookies are not part of the request event.
                let query = GetCookiesParams::builder().url(hit.url.clone()).build();
                if let Ok(Ok(r)) = tokio::time::timeout(Duration::from_secs(2), page.execute(query)).await {
                    let list: Vec<String> = r.result.cookies.iter().map(|c| format!("{}={}", c.name, c.value)).collect();
                    if !list.is_empty() {
                        headers.push(("cookie".into(), list.join("; ")));
                    }
                }
                let host = Url::parse(&hit.url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
                streams.push(ResolvedStream {
                    label: host,
                    quality: quality_label(&hit.url),
                    kind: hit.kind,
                    location: Location::Url(hit.url),
                    headers: clean_headers(headers),
                    audio: None,
                    subtitles: Vec::new(),
                });
            }
            drop_child_playlists(&mut streams);
            Ok(Sniffed { streams, subtitles: subtitles.iter().map(|u| subtitle_track(u, None)).collect() })
        }

        /// The page's HTML after its scripts ran, and its final address.
        pub async fn render(&self, app: &App, url: &Url, user_agent: Option<&str>, allow_private: bool) -> Result<(String, Url)> {
            check_url(url, allow_private)?;
            let _slot = self.slots.acquire().await.map_err(|_| AppError::Internal("Shutting down".into()))?;
            let session = Session::open(app, user_agent, allow_private).await?;
            let page = session.page.clone();
            let target = url.to_string();
            let work = async move {
                page.goto(target).await.map_err(browser_error)?;
                // Wait until the number of links stops growing.
                let (mut last, mut calm) = (0_i64, 0);
                for _ in 0..20 {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    let r = page.evaluate("document.querySelectorAll('a[href]').length").await.map_err(browser_error)?;
                    let n = r.into_value::<i64>().unwrap_or(0);
                    calm = if n == last && n > 0 { calm + 1 } else { 0 };
                    last = n;
                    if calm >= 3 {
                        break;
                    }
                }
                let html = page.content().await.map_err(browser_error)?;
                let at = page.url().await.ok().flatten().and_then(|u| Url::parse(&u).ok());
                Ok::<_, AppError>((html, at))
            };
            let result = tokio::time::timeout(TIMEOUT, work).await;
            session.close().await;
            let (html, at) = result.map_err(|_| AppError::Upstream("The page took too long to load".into()))??;
            Ok((html, at.unwrap_or_else(|| url.clone())))
        }
    }

    /// Players fetch the master playlist first and then its variants; only the master is useful.
    fn drop_child_playlists(streams: &mut Vec<ResolvedStream>) {
        let folder = |s: &ResolvedStream| match &s.location {
            Location::Url(u) => u.split(['?', '#']).next().and_then(|p| p.rsplit_once('/')).map(|(d, _)| d.to_string()),
            _ => None,
        };
        let mut masters: Vec<String> = Vec::new();
        streams.retain(|s| {
            if s.kind != StreamKind::Hls {
                return true;
            }
            let Some(dir) = folder(s) else { return true };
            let child = masters.iter().any(|m| dir.starts_with(m.as_str()));
            if !child {
                masters.push(dir);
            }
            !child
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn hls(url: &str) -> ResolvedStream {
            ResolvedStream {
                label: String::new(),
                kind: StreamKind::Hls,
                location: Location::Url(url.into()),
                headers: vec![],
                quality: None,
                audio: None,
                subtitles: vec![],
            }
        }

        #[test]
        fn variants_of_a_master_are_dropped() {
            let mut s = vec![
                hls("https://c.test/v/1/master.m3u8?t=1"),
                hls("https://c.test/v/1/720/index.m3u8"),
                hls("https://c.test/v/1/480.m3u8"),
                hls("https://d.test/other.m3u8"),
            ];
            drop_child_playlists(&mut s);
            assert_eq!(s.len(), 2);
        }

        #[test]
        fn segments_are_not_streams() {
            assert_eq!(media_kind("https://c.test/film.mp4?x"), Some(StreamKind::File));
            assert_eq!(media_kind("https://c.test/init.mp4"), None);
            assert_eq!(media_kind("https://c.test/1.ts"), None);
            assert!(is_subtitle("https://c.test/en.vtt?x=1"));
            assert!(!is_subtitle("https://c.test/thumbnails.vtt"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ad_hosts() {
        assert!(is_blocked_host("ads.doubleclick.net"));
        assert!(is_blocked_host("popads.net"));
        assert!(!is_blocked_host("notpopads.net"));
        assert!(!is_blocked_host("example.com"));
    }
}
