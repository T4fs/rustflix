//! End-to-end gates: the real server against a mock website, real FFmpeg and a real headless browser.
//! Tests that need FFmpeg or a browser say so and pass when the PC has none.

mod support;

use reqwest::{StatusCode, header};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use support::{Server, fixtures, probe};

fn text<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or_else(|| panic!("{path} missing in {v:#}"))
}

// ---- phase 1 ------------------------------------------------------------------------------------

#[tokio::test]
async fn pages_api_and_guards() {
    let s = Server::start().await;
    let home = s.get("/").await;
    assert_eq!(home.status(), 200);
    assert!(home.headers()[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/html"));
    // Firefox plays HLS with hls.js, which works in a worker.
    assert!(home.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("worker-src 'self' blob:"));
    let player = s.get("/hls.min.js").await;
    assert_eq!(player.headers()[header::CONTENT_TYPE], "application/javascript; charset=utf-8");
    assert!(player.text().await.unwrap().contains(".Hls="));
    // Deep links are pages of the app; unknown API paths are not.
    assert_eq!(s.get("/watch/conn-1/abc").await.status(), 200);
    assert_eq!(s.get("/api/nope").await.status(), 404);
    let etag = s.get("/app.js").await.headers()[header::ETAG].clone();
    let again = s.request("GET", "/app.js").header(header::IF_NONE_MATCH, etag).send().await.unwrap();
    assert_eq!(again.status(), 304);

    let fresh: Value = s.json("/api/home").await;
    assert_eq!(fresh["empty"], true);

    // DNS rebinding and cross-site writes.
    let evil = s.request("GET", "/api/settings").header(header::HOST, "evil.example.com").send().await.unwrap();
    assert_eq!(evil.status(), 403);
    let cross = s.request("POST", "/api/settings").header(header::ORIGIN, "https://evil.example.com").json(&json!({})).send().await.unwrap();
    assert_eq!(cross.status(), 403);
    let same = s.request("POST", "/api/settings").header(header::ORIGIN, &s.base).json(&json!({"debug_overlay": true})).send().await.unwrap();
    assert_eq!(same.status(), 204);
    assert_eq!(s.json("/api/settings").await["debug_overlay"], true);
}

// ---- phase 2 and 4: a website becomes an API ----------------------------------------------------

#[tokio::test]
async fn website_from_inspection_to_playback() {
    let s = Server::start().await;
    let site = s.site.clone();

    let refused = s.post("/api/connections/inspect", json!({"url": site, "allow_private_network": true})).await;
    assert_eq!(refused.status(), 403, "the risk notice comes first");
    assert_eq!(refused.json::<Value>().await.unwrap()["error"], "risk_not_accepted");
    s.accept_risk().await;
    let lan = s.post("/api/connections/inspect", json!({"url": site})).await;
    assert_eq!(lan.status(), 403, "LAN addresses need an explicit switch");

    let r = s.post("/api/connections/inspect", json!({"url": site, "allow_private_network": true})).await;
    let report: Value = r.json().await.unwrap();
    let bp = &report["blueprint"];
    assert_eq!(report["kind"], "site", "{report:#}");
    assert_eq!(text(bp, "/extractors/cards"), "div.film-card");
    assert_eq!(text(bp, "/endpoints/search_url_template"), "/search?keyword={query}");
    assert_eq!(text(bp, "/endpoints/catalog_url_template/movie"), "/movies?page={page}");
    assert_eq!(text(bp, "/stream_resolver"), "direct_regex", "{report:#}");
    assert_eq!(report["preview"].as_array().unwrap().len(), 8);

    // The live test console runs the unsaved draft.
    let t = s.post("/api/connections/test", json!({"kind": "site", "blueprint": bp, "action": "details", "item": "/movie/title-1"})).await;
    let t: Value = t.json().await.unwrap();
    assert_eq!((t["ok"].as_bool(), text(&t, "/data/title")), (Some(true), "Title 1"));
    let mut broken = bp.clone();
    broken["extractors"]["cards"] = json!("div[");
    let t = s.post("/api/connections/test", json!({"kind": "site", "blueprint": broken, "action": "home"})).await;
    assert!(text(&t.json::<Value>().await.unwrap(), "/message").contains("extractors.cards"));

    let c = s.connect("site", bp).await;
    let home = s.json("/api/home").await;
    let titles: Vec<_> = home["shelves"].as_array().unwrap().iter().map(|x| text(x, "/title").to_string()).collect();
    assert_eq!(titles, ["Mock Films • Trending now", "Mock Films • New films"]);
    let card = &home["shelves"][0]["items"][0];
    assert_eq!((text(card, "/id"), text(card, "/title"), card["year"].as_i64()), ("/movie/title-0", "Title 0", Some(2000)));

    // Pictures: WebP in, JPEG out, only with a valid signature.
    let poster = text(card, "/poster");
    let img = s.get(poster).await;
    assert_eq!(img.headers()[header::CONTENT_TYPE], "image/jpeg");
    let bytes = img.bytes().await.unwrap();
    let decoded = image::load_from_memory(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (360, 540));
    assert_eq!(s.get(&poster.replace("title", "x").replace("img", "IMG")).await.status(), 403);
    assert_eq!(s.get("/api/proxy/image?url=http%3A%2F%2F127.0.0.1%2F&w=360").await.status(), 403);

    let page2 = s.json(&format!("/api/catalog?type=movie&source={c}&page=2")).await;
    assert_eq!(text(&page2, "/items/0/title"), "Title 20");
    let found = s.json("/api/search?q=title%207").await;
    assert_eq!(found["items"].as_array().unwrap().len(), 1);

    let d = s.json(&format!("/api/details?source={c}&item=%2Fmovie%2Ftitle-1")).await;
    assert_eq!(text(&d, "/synopsis"), "What title 1 is about.");
    assert_eq!(d["genres"], json!(["Drama", "Mystery"]));

    // Watch page → embedded player → playlist. Player and CDN both insist on a Referer.
    let streams = s.json(&format!("/api/streams?source={c}&item=%2Fmovie%2Ftitle-1")).await;
    let direct = text(&streams, "/0/direct_url").to_string();
    let r = s.get(&direct).await;
    assert_eq!(r.headers()[header::CONTENT_TYPE], "application/vnd.apple.mpegurl");
    assert_eq!(r.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
    let master = r.text().await.unwrap();
    assert!(!master.contains("127.0.0.1") && !master.contains("hevc"), "{master}");
    let variant = master.lines().find(|l| l.starts_with("/api/")).unwrap();
    let playlist = s.get(variant).await.text().await.unwrap();
    assert!(playlist.contains("URI=\""), "{playlist}");
    let key = playlist.split("URI=\"").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(s.get(key).await.bytes().await.unwrap().len(), 16);
    let segment = playlist.lines().find(|l| l.ends_with(".ts")).unwrap();
    let seg = s.request("GET", segment).header(header::RANGE, "bytes=0-99").send().await.unwrap();
    assert_eq!((seg.status(), seg.headers()[header::CONTENT_TYPE].to_str().unwrap()), (StatusCode::PARTIAL_CONTENT, "video/mp2t"));
    assert_eq!(seg.bytes().await.unwrap().len(), 100);

    let vtt = s.get(text(&streams, "/0/subtitles/0/url")).await.text().await.unwrap();
    assert!(vtt.starts_with("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\ncafé"), "{vtt}");

    // Series.
    let d = s.json(&format!("/api/details?source={c}&item=%2Ftv%2Fshow-1")).await;
    assert_eq!(d["seasons"][0]["episodes"].as_array().unwrap().len(), 3);
    let ep = text(&d, "/seasons/0/episodes/1/id").replace('/', "%2F");
    assert_eq!(s.get(&format!("/api/streams?source={c}&item=%2Ftv%2Fshow-1&episode={ep}")).await.status(), 200);

    // Health, export without secrets, switching off.
    let id = c.trim_start_matches("conn-").to_string();
    let h: Value = s.post(&format!("/api/connections/{id}/check"), json!({})).await.json().await.unwrap();
    assert!(text(&h, "/status").starts_with("Online • "), "{h}");
    let e = s.json(&format!("/api/connections/{id}/export")).await;
    assert_eq!((text(&e, "/kind"), e["blueprint"]["base_url"].as_str()), ("site", Some(site.as_str())));
    let off = s.request("PUT", &format!("/api/connections/{id}")).json(&json!({"enabled": false})).send().await.unwrap();
    assert_eq!(off.status(), 200);
    assert_eq!(s.json("/api/home").await["empty"], true);
    assert_eq!(s.get(&format!("/api/details?source={c}&item=x")).await.status(), 404);
}

#[tokio::test]
async fn seasons_listed_as_separate_titles_become_a_selector() {
    let s = Server::start().await;
    s.accept_risk().await;
    let r = s.post("/api/connections/inspect", json!({"url": s.site, "allow_private_network": true})).await;
    let c = s.connect("site", &r.json::<Value>().await.unwrap()["blueprint"]).await;
    let list = s.json(&format!("/api/seasons?source={c}&item=%2Ftv%2Fstar-harbor-season-2")).await;
    let row: Vec<_> = list.as_array().unwrap().iter().map(|e| (text(e, "/label"), text(e, "/item_id"), e["current"] == true)).collect();
    assert_eq!(row, [
        ("Season 1", "/tv/star-harbor", false),
        ("OVA", "/tv/star-harbor-ova", false),
        ("Season 2", "/tv/star-harbor-season-2", true),
        ("The Movie", "/tv/star-harbor-the-movie", false),
    ]);
    assert!(text(&list, "/0/poster").starts_with("/api/proxy/image?"));
    // A title without siblings has nothing to select.
    assert_eq!(s.json(&format!("/api/seasons?source={c}&item=%2Fmovie%2Ftitle-1")).await, json!([]));
}

#[tokio::test]
async fn addresses_with_a_path_work() {
    let s = Server::start().await;
    s.accept_risk().await;
    // Entered directly, and reached from a welcome page without titles.
    for path in ["/home", "/welcome"] {
        let r = s.post("/api/connections/inspect", json!({"url": format!("{}{path}", s.site), "allow_private_network": true})).await;
        let report: Value = r.json().await.unwrap();
        assert_eq!(text(&report, "/blueprint/endpoints/home"), "/home", "{report:#}");
        assert_eq!(report["preview"].as_array().unwrap().len(), 8, "{report:#}");
    }
    // Filled in by hand, with the path in base_url.
    let bp = json!({"base_url": format!("{}/home", s.site), "allow_private_network": true, "extractors": {"cards": "div.film-card", "title": "h3"}});
    let t = s.post("/api/connections/test", json!({"kind": "site", "blueprint": bp, "action": "home"})).await;
    let t: Value = t.json().await.unwrap();
    assert_eq!(text(&t, "/data/shelves/0/items/0/id"), "/movie/title-0", "{t:#}");
}

#[tokio::test]
async fn stremio_addons_share_ids_and_m3u_lists_work() {
    let s = Server::start().await;
    s.accept_risk().await;
    for (path, kind) in [("/catalog-addon/manifest.json", "stremio"), ("/stream-addon/manifest.json", "stremio"), ("/list.m3u", "m3u")] {
        let r = s.post("/api/connections/inspect", json!({"url": format!("{}{path}", s.site), "allow_private_network": true})).await;
        let report: Value = r.json().await.unwrap();
        assert_eq!(report["kind"], kind, "{report:#}");
        s.connect(kind, &report["blueprint"]).await;
    }
    let sources = s.json("/api/sources").await;
    let id = |name: &str| {
        let list = sources.as_array().unwrap();
        list.iter().find(|x| text(x, "/name") == name).map(|x| text(x, "/id").to_string()).unwrap_or_else(|| panic!("{name} in {sources}"))
    };
    let catalog = id("Catalog");
    let list = s.json(&format!("/api/catalog?type=movie&source={catalog}")).await;
    assert_eq!(text(&list, "/items/0/id"), "movie|tt001");
    // The catalog add-on has no streams; the other add-on answers for the same id.
    let streams = s.json(&format!("/api/streams?source={catalog}&item=movie%7Ctt001")).await;
    assert_eq!(streams.as_array().unwrap().len(), 1, "torrents are skipped: {streams}");
    assert_eq!(text(&streams, "/0/label"), "Streams: Direct");

    let m3u = id("127.0.0.1");
    let home = s.json(&format!("/api/catalog?type=tv&source={m3u}")).await;
    assert_eq!((text(&home, "/items/0/title"), text(&home, "/genres/0")), ("Channel One", "News"));
    let item = text(&home, "/items/0/id");
    let streams = s.json(&format!("/api/streams?source={m3u}&item={item}")).await;
    assert!(text(&streams, "/0/direct_url").ends_with("/master.m3u8"));
}

/// "Getting started" picks sources by their type, so a list of anime has to appear as anime.
#[tokio::test]
async fn a_list_of_anime_is_anime_and_webm_plays_where_it_can() {
    let s = Server::start().await;
    s.accept_risk().await;
    let bp = json!({"display_name": "Free Anime", "base_url": format!("{}/anime.m3u", s.site), "allow_private_network": true, "media_types": ["anime"]});
    let c = s.connect("m3u", &bp).await;
    let list = s.json(&format!("/api/catalog?type=anime&source={c}")).await;
    assert_eq!((list["items"].as_array().unwrap().len(), text(&list, "/items/0/media_type")), (2, "anime"), "{list:#}");
    assert!(s.json(&format!("/api/catalog?type=movie&source={c}")).await["items"].as_array().unwrap().is_empty());
    let one = list["items"].as_array().unwrap().iter().find(|i| i["title"] == "One").unwrap();
    let ask = format!("/api/streams?source={c}&item={}", text(one, "/id"));
    // An old tablet gets it converted, a browser that knows WebM plays it as it is.
    assert!(s.json(&ask).await[0]["direct_url"].is_null());
    let direct = s.json(&format!("{ask}&webm=1")).await;
    assert!(text(&direct, "/0/direct_url").starts_with("/api/proxy/media/"), "{direct:#}");
    assert_eq!(text(&direct, "/0/recommended"), "direct");
}

#[tokio::test]
async fn the_fastest_dub_plays_first_and_sub_is_the_fallback() {
    let s = Server::start().await;
    s.accept_risk().await;
    let bp = json!({"display_name": "Servers", "base_url": format!("{}/servers/manifest.json", s.site), "allow_private_network": true});
    let c = s.connect("stremio", &bp).await;
    let order = async |item: &str| -> Vec<String> {
        let list = s.json(&format!("/api/streams?source={c}&item=movie%7C{item}")).await;
        list.as_array().unwrap().iter().map(|x| text(x, "/label").to_string()).collect()
    };
    // A dub that does not work must not win over a sub that does.
    assert_eq!(order("dubbed").await, ["Dub fast", "Dub slow", "Sub fast", "Dub dead"]);
    assert_eq!(order("subbed").await, ["Sub fast", "Sub slow"]);
    // An error page in the place of the video does not count as working, and what needs converting comes last.
    assert_eq!(order("mixed").await, ["Dub slow", "Dub odd", "Sub fast", "Dub page"]);
}

#[tokio::test]
async fn a_server_chosen_by_hand_stays_the_first_choice() {
    let s = Server::start().await;
    s.accept_risk().await;
    let bp = json!({"display_name": "Servers", "base_url": format!("{}/servers/manifest.json", s.site), "allow_private_network": true});
    let c = s.connect("stremio", &bp).await;
    let first = async |s: &Server, item: &str| -> (String, bool) {
        let list = s.json(&format!("/api/streams?source={c}&item=movie%7C{item}")).await;
        (text(&list, "/0/label").to_string(), list[0]["favourite"] == true)
    };
    let choose = async |s: &Server, label: &str| s.post("/api/streams/server", json!({"source": c, "label": label})).await.status();
    assert_eq!(first(&s, "dubbed").await, ("Dub fast".to_string(), false));
    assert_eq!(choose(&s, "Dub slow").await, 204);
    assert_eq!(first(&s, "dubbed").await, ("Dub slow".to_string(), true));
    // Remembered after a restart, and for the next title.
    let s = s.restart().await;
    assert_eq!(first(&s, "mixed").await, ("Dub slow".to_string(), true));
    // One that does not work is passed over, and a sub does not win over a dub.
    assert_eq!(choose(&s, "Dub dead").await, 204);
    assert_eq!(first(&s, "dubbed").await, ("Dub fast".to_string(), false));
    assert_eq!(choose(&s, "Sub fast").await, 204);
    assert_eq!(first(&s, "dubbed").await, ("Dub fast".to_string(), false));
    assert_eq!(first(&s, "subbed").await, ("Sub fast".to_string(), true));
    assert_eq!(s.post("/api/streams/server", json!({"source": "conn-99", "label": "x"})).await.status(), 404);
}

#[tokio::test]
async fn several_players_are_opened_at_the_same_time() {
    let s = Server::start().await;
    s.accept_risk().await;
    let bp = json!({"display_name": "Films", "base_url": s.site, "allow_private_network": true, "extractors": {"embed_or_stream_url": "iframe@src"}});
    let c = s.connect("site", &bp).await;
    let start = Instant::now();
    let list = s.json(&format!("/api/streams?source={c}&item=%2Fmany%2Fplayers")).await;
    assert_eq!(list.as_array().unwrap().len(), 8, "{list:#}");
    // One after the other they would take at least four seconds.
    assert!(start.elapsed() < Duration::from_millis(3500), "{:?}", start.elapsed());
    // A site that is busy for a moment is asked a second time.
    assert_eq!(s.get(&format!("/api/streams?source={c}&item=%2Fbusy%2Fplayer")).await.status(), 200);
}

#[tokio::test]
async fn servers_without_range_support_are_adapted() {
    let s = Server::start().await;
    s.accept_risk().await;
    let bp = json!({"display_name": "Files", "base_url": format!("{}/files.m3u", s.site), "allow_private_network": true});
    let c = s.connect("m3u", &bp).await;
    let list = s.json(&format!("/api/catalog?type=movie&source={c}")).await;
    let streams = s.json(&format!("/api/streams?source={c}&item={}", text(&list, "/items/0/id"))).await;
    let url = text(&streams, "/0/direct_url");
    // Safari starts with this probe and gives up unless it gets a 206.
    let r = s.request("GET", url).header(header::RANGE, "bytes=0-1").send().await.unwrap();
    assert_eq!(r.status(), 206);
    assert_eq!(r.headers()[header::CONTENT_RANGE], "bytes 0-1/1000");
    assert_eq!(r.headers()[header::CONTENT_TYPE], "video/mp4");
    assert_eq!(r.bytes().await.unwrap().as_ref(), [0, 1]);
    let r = s.request("GET", url).header(header::RANGE, "bytes=998-").send().await.unwrap();
    assert_eq!(r.bytes().await.unwrap().as_ref(), [(998 % 256) as u8, (999 % 256) as u8]);
    let r = s.request("GET", url).header(header::RANGE, "bytes=5000-").send().await.unwrap();
    assert_eq!(r.status(), 416);
}

// ---- phase 3 ------------------------------------------------------------------------------------

#[tokio::test]
async fn local_files_directly_and_transcoded() {
    let Some(f) = fixtures().await else { return };
    let s = Server::start_with_tools().await;
    let r = s.post("/api/libraries", json!({"folder_path": f.library, "media_type": "movie"})).await;
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    let source = "local-1";
    let list = s.json(&format!("/api/catalog?type=movie&source={source}&sort=title")).await;
    let ids: Vec<(&str, &str)> = list["items"].as_array().unwrap().iter().map(|i| (text(i, "/title"), text(i, "/id"))).collect();
    assert_eq!(ids.iter().map(|i| i.0).collect::<Vec<_>>(), ["Hard Film", "Plain Film"]);

    // H.264/AAC MP4: direct, with byte ranges.
    let plain = s.json(&format!("/api/streams?source={source}&item={}", ids[1].1)).await;
    assert_eq!((text(&plain, "/0/recommended"), &plain[0]["reason"]), ("direct", &Value::Null));
    let r = s.request("GET", text(&plain, "/0/direct_url")).header(header::RANGE, "bytes=0-1").send().await.unwrap();
    assert_eq!((r.status(), r.headers()[header::CONTENT_TYPE].to_str().unwrap()), (StatusCode::PARTIAL_CONTENT, "video/mp4"));

    // A frame of the video stands in for missing artwork.
    let img = s.get(text(&list, "/items/1/poster")).await.bytes().await.unwrap();
    assert_eq!(image::guess_format(&img).unwrap(), image::ImageFormat::Jpeg);

    // 10-bit HEVC with 5.1 Opus in MKV: converted.
    let hard = s.json(&format!("/api/streams?source={source}&item={}", ids[0].1)).await;
    assert_eq!(text(&hard, "/0/recommended"), "safe");
    let vtt = s.get(text(&hard, "/0/subtitles/0/url")).await.text().await.unwrap();
    assert!(vtt.starts_with("WEBVTT") && vtt.contains("Embedded line"), "{vtt}");

    let playlist = s.get(&format!("{}?client=ipad", text(&hard, "/0/safe_url"))).await;
    assert_eq!(playlist.status(), 200);
    let playlist = playlist.text().await.unwrap();
    let segments: Vec<&str> = playlist.lines().filter(|l| l.starts_with("/api/")).collect();
    assert_eq!(segments.len(), 10, "{playlist}");
    assert!(playlist.contains("#EXT-X-ENDLIST"));
    let first = s.get(segments[0]).await;
    assert_eq!(first.headers()[header::CONTENT_TYPE], "video/mp2t");
    // Jump to the end, as a seek would.
    let last = s.get(segments[8]).await.bytes().await.unwrap();
    let p = probe(&first.bytes().await.unwrap()).await;
    let video = &p["streams"].as_array().unwrap().iter().find(|x| x["codec_type"] == "video").unwrap().clone();
    let audio = &p["streams"].as_array().unwrap().iter().find(|x| x["codec_type"] == "audio").unwrap().clone();
    assert_eq!((text(video, "/codec_name"), text(video, "/profile"), text(video, "/pix_fmt")), ("h264", "High", "yuv420p"));
    assert!(video["level"].as_i64().unwrap() <= 41, "{video}");
    assert_eq!((text(audio, "/codec_name"), audio["channels"].as_i64()), ("aac", Some(2)));
    let start = |p: &Value| text(p, "/format/start_time").parse::<f64>().unwrap();
    let gap = start(&probe(&last).await) - start(&p);
    assert!((gap - 32.0).abs() < 0.3, "segment 8 must sit 32 s after segment 0, not {gap}");

    // Idle sessions leave no process and no files, and still continue when asked again.
    assert!(s.app.transcoder.running().await <= 1);
    s.app.transcoder.reap(Duration::ZERO).await;
    let deadline = Instant::now() + Duration::from_secs(8);
    while s.segment_files() > 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!((s.app.transcoder.running().await, s.segment_files()), (0, 0));
    assert_eq!(s.get(segments[2]).await.status(), 200);
    s.app.transcoder.shutdown().await;
    assert_eq!((s.app.transcoder.running().await, s.segment_files()), (0, 0));
}

#[tokio::test]
async fn remote_streams_are_transcoded_through_the_proxy() {
    let Some(_) = fixtures().await else { return };
    let s = Server::start_with_tools().await;
    s.accept_risk().await;
    let bp = json!({"display_name": "Films", "base_url": s.site, "allow_private_network": true, "extractors": {"embed_or_stream_url": "iframe@src"}});
    let c = s.connect("site", &bp).await;
    let streams = s.json(&format!("/api/streams?source={c}&item=%2Fmovie%2Ftitle-1")).await;
    let r = s.get(&format!("{}?client=a", text(&streams, "/0/safe_url"))).await;
    let status = r.status();
    let playlist = r.text().await.unwrap();
    assert_eq!(status, 200, "{playlist}");
    let segment = playlist.lines().find(|l| l.starts_with("/api/")).unwrap();
    let p = probe(&s.get(segment).await.bytes().await.unwrap()).await;
    assert!(p["streams"].as_array().unwrap().iter().any(|x| x["codec_name"] == "h264"), "{p}");
    // Direct playback problems are explained by looking inside the stream.
    let check = s.json(&format!("/api/streams/{}/check", text(&streams, "/0/id"))).await;
    assert_eq!(check["problem"], Value::Null, "{check}");
    s.app.transcoder.shutdown().await;
}

#[tokio::test]
async fn avif_pictures_are_converted_with_ffmpeg() {
    let Some(f) = fixtures().await else { return };
    let s = Server::start_with_tools().await;
    let avif = std::fs::read(&f.avif).unwrap();
    let jpeg = rustflix::proxy::image::convert(&s.app, avif, 160).await.unwrap();
    let img = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((image::guess_format(&jpeg).unwrap(), img.width()), (image::ImageFormat::Jpeg, 160));
}

// ---- phase 4: headless sniffer ------------------------------------------------------------------

#[tokio::test]
async fn sniffer_finds_streams_that_only_scripts_request() {
    let s = Server::start_with_tools().await;
    if s.app.tools().browser.is_none() {
        eprintln!("skipped: no browser on this PC");
        return;
    }
    support::film_ready().await;
    s.accept_risk().await;
    let bp = json!({"display_name": "Scripted", "base_url": s.site, "allow_private_network": true, "stream_resolver": "headless_sniff"});
    let c = s.connect("site", &bp).await;
    let r = s.get(&format!("/api/streams?source={c}&item=%2Fscripted%2F1")).await;
    let status = r.status();
    let streams: Value = r.json().await.unwrap();
    assert_eq!(status, 200, "{streams}");
    // The player sits in an iframe on another host name and needs a click; variants are folded into the master.
    assert_eq!(streams.as_array().unwrap().len(), 1, "{streams}");
    assert_eq!(text(&streams, "/0/subtitles/0/label"), "english");
    // The CDN wants the Referer and cookie the browser sent.
    let master = s.get(text(&streams, "/0/direct_url")).await;
    assert_eq!(master.status(), 200, "{}", master.text().await.unwrap());
    let seen = s.site_log();
    assert!(!seen.iter().any(|l| l.contains("/popup")), "pop-ups must not open: {seen:?}");

    // Lists that only exist after scripts ran.
    let r = s.post("/api/connections/inspect", json!({"url": format!("{}/scripted-list", s.site), "allow_private_network": true})).await;
    let report: Value = r.json().await.unwrap();
    assert_eq!(text(&report, "/blueprint/document"), "rendered", "{report:#}");
    assert_eq!(text(&report, "/preview/0/title"), "Scripted 0");
    let left: Vec<_> = std::fs::read_dir(s.app.cfg.browser_dir()).into_iter().flatten().flatten().collect();
    assert!(left.len() <= 1, "profiles are deleted: {left:?}");
}

// ---- profiles, filters, suggestions and sharing ------------------------------------------------------

#[tokio::test]
async fn every_profile_has_its_own_progress_and_list() {
    let s = Server::start().await;
    let people = s.json("/api/profiles").await;
    assert_eq!((text(&people, "/profiles/0/name"), &people["current"]), ("Me", &people["profiles"][0]["id"]));
    let mia: Value = s.post("/api/profiles", json!({"name": " Mia ", "avatar": "cat"})).await.json().await.unwrap();
    assert_eq!(text(&mia, "/name"), "Mia");
    let cookie = format!("theme=dark; rf-profile={}", mia["id"]);
    let ask = async |method: &str, path: &str, cookie: &str, body: Value| -> Value {
        let r = s.request(method, path).header(header::COOKIE, cookie).json(&body).send().await.unwrap();
        let text = r.text().await.unwrap();
        serde_json::from_str(&text).unwrap_or(Value::Null)
    };
    let p = json!({"source_id": "conn-1", "item_id": "/tv/x", "episode_id": "1", "title": "X", "media_type": "tv", "position_secs": 600, "duration_secs": 1400});
    ask("POST", "/api/progress", &cookie, p).await;
    ask("POST", "/api/mylist", &cookie, json!({"source_id": "conn-1", "item_id": "/tv/y", "title": "Y", "media_type": "tv"})).await;
    let home = async |cookie: &str| ask("GET", "/api/home", cookie, Value::Null).await["continue_watching"].as_array().unwrap().len();
    assert_eq!((home(&cookie).await, home("").await, home("rf-profile=999").await), (1, 0, 0), "an unknown profile is the first one");
    assert_eq!(ask("GET", "/api/mylist", &cookie, Value::Null).await.as_array().unwrap().len(), 1);
    assert_eq!(s.json("/api/mylist").await, json!([]));
    let changed = ask("PUT", &format!("/api/profiles/{}", mia["id"]), "", json!({"name": "Mia B.", "avatar": "owl"})).await;
    assert_eq!((text(&changed, "/name"), text(&changed, "/avatar")), ("Mia B.", "owl"));
    let gone = s.request("DELETE", &format!("/api/profiles/{}", mia["id"])).send().await.unwrap();
    assert_eq!(gone.status(), 204);
    let last = s.request("DELETE", &format!("/api/profiles/{}", people["current"])).send().await.unwrap();
    assert_eq!(last.status(), 400, "one has to stay");
}

#[tokio::test]
async fn filters_and_suggestions_know_what_the_pages_say() {
    let s = Server::start().await;
    s.accept_risk().await;
    let r = s.post("/api/connections/inspect", json!({"url": s.site, "allow_private_network": true})).await;
    let c = s.connect("site", &r.json::<Value>().await.unwrap()["blueprint"]).await;
    s.json("/api/home").await;
    // The lists say in which year a film was made but nothing about genres, so what may fit is read while somebody waits.
    let wish = "/api/titles?type=movie&genre=mystery&season=spring&status=finished&year=2003&sort=title";
    let mut found = s.json(wish).await;
    assert_eq!((found["total"].as_u64(), found["learning"].as_bool()), (Some(0), Some(true)), "{found:#}");
    for round in 1..=12 {
        rustflix::learn::step(&s.app).await;
        found = s.json(wish).await;
        assert!(round < 3 || found["total"].as_u64().unwrap() > 0, "something is there within three steps: {found:#}");
    }
    assert!(found["total"].as_u64().unwrap() >= 5 && found["learning"] == true, "this site always has more: {found:#}");
    assert_eq!((text(&found, "/items/0/facts/status"), found["items"][0]["year"].as_i64()), ("finished", Some(2003)));
    let choices = s.json("/api/titles/choices?type=movie").await;
    let (known, read) = (choices["known"].as_u64().unwrap(), choices["read"].as_u64().unwrap());
    assert!(known > 100 && read == found["total"].as_u64().unwrap() && read < known / 10, "nothing else was read: {choices:#}");
    assert_eq!(s.json("/api/titles?type=movie&genre=western").await["total"], 0);
    assert_eq!(s.json(&format!("/api/titles?type=movie&source={c}&q=title%201&sort=title")).await["items"][0]["title"], "Title 1");

    // Suggestions follow what was watched, and leave it out.
    assert_eq!(s.json("/api/home").await["suggestions"]["items"], json!([]));
    let p = json!({"source_id": c, "item_id": "/movie/title-1", "title": "Title 1", "media_type": "movie", "position_secs": 5000, "duration_secs": 5400});
    s.post("/api/progress", p).await;
    // With nobody at a filter, the page of what was watched is read before all others.
    tokio::time::sleep(Duration::from_secs(16)).await;
    rustflix::learn::step(&s.app).await;
    let home = s.json("/api/home").await;
    let items = home["suggestions"]["items"].as_array().unwrap();
    assert!(items.len() >= 10 && items.iter().all(|i| i["title"] != "Title 1" && i["fit"].as_u64().is_some_and(|f| f >= 50)), "{home:#}");
    assert!(!items[0]["genres"].as_array().unwrap().is_empty(), "titles whose page is known come first");
}

#[tokio::test]
async fn connections_are_shown_to_others_until_hidden_and_without_secrets() {
    let (a, b) = (Server::start().await, Server::start().await);
    a.accept_risk().await;
    b.accept_risk().await;
    let bp = json!({"display_name": "Films", "base_url": "https://films.example.com", "headers": {"Cookie": "session=1", "Referer": "https://films.example.com/"},
        "allow_private_network": true, "extractors": {"cards": "div.card"}});
    let id = a.connect("site", &bp).await.replace("conn-", "");
    let address = a.base.replace("http://", "");
    let look = async || b.json(&format!("/api/nearby?address={address}")).await;
    let show = async |on: bool| a.request("PUT", &format!("/api/connections/{id}")).json(&json!({"shared": on})).send().await.unwrap().status();
    assert_eq!(look().await["others"][0]["connections"].as_array().unwrap().len(), 1, "a new connection is visible at home");
    assert_eq!(show(false).await, 200);
    assert_eq!(look().await["others"][0]["connections"], json!([]), "until its owner hides it");
    assert_eq!(show(true).await, 200);
    a.post("/api/settings", json!({"device_name": "Living room"})).await;
    let seen = look().await;
    let offer = &seen["others"][0]["connections"][0];
    assert_eq!((text(&seen, "/others/0/name"), text(offer, "/host"), offer["have"].as_bool()), ("Living room", "films.example.com", Some(false)));
    assert!(!seen.to_string().contains("session") && offer["blueprint"].get("allow_private_network").is_none(), "{seen:#}");
    // One click: the offer is a complete connection.
    b.connect("site", &offer["blueprint"]).await;
    assert_eq!(look().await["others"][0]["connections"][0]["have"], true);

    // A playlist with the password in its address stays at home.
    let own = a.connect("m3u", &json!({"display_name": "TV", "base_url": "https://tv.example.com/get.php?username=me&password=1234"})).await.replace("conn-", "");
    let refused = a.request("PUT", &format!("/api/connections/{own}")).json(&json!({"shared": true})).send().await.unwrap();
    assert_eq!(refused.status(), 400);
    assert_eq!(look().await["others"][0]["connections"].as_array().unwrap().len(), 1);

    // The same as a text for a friend.
    let code = a.json("/api/shared/code").await;
    let read = b.post("/api/shared/code", json!({"code": format!("look at this: {}", text(&code, "/code"))})).await;
    assert_eq!(text(&read.json::<Value>().await.unwrap(), "/connections/0/name"), "Films");
    assert_eq!(b.post("/api/shared/code", json!({"code": "hello"})).await.status(), 400);
    // A single one, to suggest it for the public list; not the one with the password.
    let one = a.json(&format!("/api/shared/code?id={id}")).await;
    assert_eq!((one["count"].as_u64(), text(&one, "/code").starts_with("RUSTFLIX1.")), (Some(1), true));
    assert_eq!(a.get(&format!("/api/shared/code?id={own}")).await.status(), 400);
    // Only addresses at home are asked.
    assert_eq!(b.get("/api/nearby?address=8.8.8.8:80").await.status(), 403);
    assert_eq!(a.get(&format!("/api/nearby?address={address}")).await.status(), 400, "that is itself");
}

/// Announces itself in the network this machine is in, so it only runs when asked for: `cargo test -- --ignored`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the network"]
async fn two_rustflixes_in_one_network_find_each_other() {
    let start = async |name: &str| {
        let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("nearby-{:016x}", rand::random::<u64>()));
        let cfg = rustflix::config::Config { host: "0.0.0.0".into(), port: 0, cache_dir: dir.join("cache"), data_dir: dir, mdns: true, folders: Vec::new() };
        let server = rustflix::server::Server::start(cfg).await.unwrap();
        assert!(server.announced(), "no network here");
        let app = server.app.clone();
        app.db.set_setting("device_name", &name).unwrap();
        tokio::spawn(async move { server.run(std::future::pending()).await.unwrap() });
        app
    };
    let (kitchen, attic) = (start("Kitchen").await, start("Attic").await);
    let names = async |app| rustflix::nearby::others(app).await.into_iter().map(|s| s.name).collect::<Vec<_>>();
    for _ in 0..80 {
        if names(&kitchen).await == ["Attic"] && names(&attic).await == ["Kitchen"] {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("Kitchen sees {:?}, Attic sees {:?}", kitchen.peers(), attic.peers());
}

// ---- phase 6 ------------------------------------------------------------------------------------

#[tokio::test]
async fn progress_and_my_list_survive_a_restart() {
    let s = Server::start().await;
    let mut p = json!({"source_id": "conn-1", "item_id": "/tv/x", "episode_id": "e1", "episode_label": "S1 E1", "title": "X",
        "media_type": "tv", "position_secs": 61.5, "duration_secs": 1000.0, "poster_url": "https://evil.example.com/track.gif"});
    assert_eq!(s.post("/api/progress", p.clone()).await.status(), 204);
    let item = json!({"source_id": "conn-1", "item_id": "/tv/x", "title": "X", "media_type": "tv", "year": 2001});
    assert_eq!(s.post("/api/mylist", item).await.status(), 204);
    let s = s.restart().await;
    let home = s.json("/api/home").await;
    let card = &home["continue_watching"][0];
    assert_eq!((card["position_secs"].as_f64(), &card["poster_url"]), (Some(61.5), &Value::Null), "only own pictures are kept");
    assert_eq!(s.json("/api/mylist").await[0]["year"], 2001);

    p["position_secs"] = json!(950.0);
    s.post("/api/progress", p.clone()).await;
    assert_eq!(s.json("/api/progress?source=conn-1&item=%2Ftv%2Fx").await[0]["completed"], true);
    assert_eq!(s.json("/api/home").await["continue_watching"], json!([]));
    // Continue Watching goes on with the next episode, whose picture must be one of ours.
    p["next"] = json!({"id": "/tv/x-2", "label": "Episode 2", "poster_url": "https://example.com/spy.gif"});
    s.post("/api/progress", p.clone()).await;
    let home = s.json("/api/home").await;
    let next = &home["continue_watching"][0];
    assert_eq!((text(next, "/episode_id"), text(next, "/episode_label"), next["position_secs"].as_f64()), ("/tv/x-2", "Episode 2", Some(0.0)));
    assert!(!next.to_string().contains("spy"), "{next}");
    p["position_secs"] = json!(-1);
    assert_eq!(s.post("/api/progress", p).await.status(), 400);
    let gone = s.request("DELETE", "/api/mylist?source=conn-1&item=%2Ftv%2Fx").send().await.unwrap();
    assert_eq!((gone.status(), s.json("/api/mylist").await), (StatusCode::NO_CONTENT, json!([])));
}
