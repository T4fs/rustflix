//! Line-by-line `.m3u8` rewriting, modelled on the rule pipeline of iori-rs/shizu (MIT).
//!
//! Differences from shizu: the result is tailored to iOS 10 (variants the iPad 4 cannot decode and
//! low-latency tags are removed), and there is no DRM handling: protected playlists are reported as unsupported.

use crate::error::{AppError, Result};
use url::Url;

/// What an address in a playlist points at; decides the shape of its local replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Playlist,
    Segment(&'static str),
    Key,
}

impl Role {
    pub fn path(self, id: usize) -> String {
        match self {
            Self::Playlist => format!("p/{id}.m3u8"),
            Self::Segment(ext) => format!("s/{id}.{ext}"),
            Self::Key => format!("k/{id}.key"),
        }
    }
}

/// Who will read the rewritten playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// Safari on the iPad 4: hide variants it cannot decode, unless that would hide all of them.
    Ipad,
    /// FFmpeg: keep only the best variant up to 1080p, so it does not open every quality at once.
    Transcoder,
}

/// `(name, value)` pairs of an attribute list; commas inside quotes do not split.
pub fn attributes(list: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let (mut start, mut quoted) = (0, false);
    let bytes = list.as_bytes();
    for i in 0..=bytes.len() {
        let end = i == bytes.len();
        if !end && bytes[i] == b'"' {
            quoted = !quoted;
        }
        if end || (bytes[i] == b',' && !quoted) {
            if let Some((k, v)) = list[start..i].split_once('=') {
                out.push((k.trim(), v.trim()));
            }
            start = i + 1;
        }
    }
    out
}

fn attr<'a>(attrs: &[(&'a str, &'a str)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim_matches('"'))
}

fn replace_uri(line: &str, attrs: &[(&str, &str)], new: &str) -> String {
    match attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case("URI")) {
        // `value` is a slice of `line`, so its position is exact even if the text repeats elsewhere.
        Some((_, value)) => {
            let at = value.as_ptr() as usize - line.as_ptr() as usize;
            format!("{}\"{new}\"{}", &line[..at], &line[at + value.len()..])
        }
        None => line.to_string(),
    }
}

fn segment_ext(url: &Url, after_map: bool) -> &'static str {
    let path = url.path().to_ascii_lowercase();
    let ext = path.rsplit('/').next().and_then(|f| f.rsplit_once('.')).map_or("", |(_, e)| e);
    match ext {
        "ts" | "m2ts" => "ts",
        "m4s" | "cmfv" | "cmfa" => "m4s",
        "mp4" | "m4v" => "mp4",
        "m4a" => "m4a",
        "aac" => "aac",
        "ac3" => "ac3",
        "mp3" => "mp3",
        "vtt" | "webvtt" => "vtt",
        _ if after_map => "m4s",
        _ => "ts",
    }
}

fn resolution_height(attrs: &[(&str, &str)]) -> Option<u32> {
    let (w, h) = attr(attrs, "RESOLUTION")?.split_once(['x', 'X'])?;
    // The short side, so portrait video is judged correctly.
    Some(w.trim().parse::<u32>().ok()?.min(h.trim().parse().ok()?))
}

/// Which `#EXT-X-STREAM-INF` entries to keep, in playlist order.
fn keep_variants(variants: &[Vec<(&str, &str)>], audience: Audience) -> Vec<bool> {
    match audience {
        Audience::Ipad => {
            let ok: Vec<bool> = variants.iter().map(|v| variant_ok(v)).collect();
            if ok.contains(&true) { ok } else { vec![true; variants.len()] }
        }
        Audience::Transcoder => {
            let rank = |v: &Vec<(&str, &str)>| {
                let height = resolution_height(v).unwrap_or(0);
                let bandwidth = attr(v, "BANDWIDTH").and_then(|b| b.parse::<u64>().ok()).unwrap_or(0);
                // Within 1080p the largest wins; if everything is larger, the smallest wins.
                (height <= 1088, if height <= 1088 { i64::from(height) } else { -i64::from(height) }, bandwidth)
            };
            let best = (0..variants.len()).max_by_key(|i| rank(&variants[*i]));
            (0..variants.len()).map(|i| Some(i) == best).collect()
        }
    }
}

/// Can the iPad 4 (A6X: H.264 up to 1080p30, High 4.1, AAC) play this variant? Unknown means yes.
fn variant_ok(attrs: &[(&str, &str)]) -> bool {
    if let Some(codecs) = attr(attrs, "CODECS") {
        let undecodable = ["hvc1", "hev1", "dvh1", "dvhe", "av01", "vp09", "vp9", "vp8", "opus", "ec-3", "ac-3", "flac"];
        let bad = |c: &str| undecodable.iter().any(|u| c.trim().to_lowercase().starts_with(u));
        if codecs.split(',').any(bad) {
            return false;
        }
    }
    let fps = attr(attrs, "FRAME-RATE").and_then(|f| f.parse::<f32>().ok()).unwrap_or(0.0);
    resolution_height(attrs).is_none_or(|h| h <= 1088 && !(h > 720 && fps > 31.0))
}

fn is_drm(attrs: &[(&str, &str)]) -> bool {
    let method = attr(attrs, "METHOD").unwrap_or("NONE").to_uppercase();
    if method == "NONE" {
        return false;
    }
    let plain_key = attr(attrs, "KEYFORMAT").is_none_or(|f| f.eq_ignore_ascii_case("identity"));
    !plain_key || !matches!(method.as_str(), "AES-128" | "SAMPLE-AES")
}

/// Low-latency HLS and other tags that iOS 10 does not know and that carry their own addresses.
const DROPPED_TAGS: &[&str] = &[
    "#EXT-X-PART:",
    "#EXT-X-PART-INF:",
    "#EXT-X-PRELOAD-HINT:",
    "#EXT-X-RENDITION-REPORT:",
    "#EXT-X-SERVER-CONTROL:",
    "#EXT-X-CONTENT-STEERING:",
    "#EXT-X-DATERANGE:",
    "#EXT-X-SESSION-DATA:",
    "#EXT-X-SESSION-KEY:",
    "#EXT-X-I-FRAME-STREAM-INF:",
    "#EXT-X-IMAGE-STREAM-INF:",
];

/// Rewrites every address in `text`. `link` receives the absolute upstream address and returns the local one.
pub fn rewrite(text: &str, base: &Url, audience: Audience, mut link: impl FnMut(Role, &Url) -> String) -> Result<String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with("#EXTM3U") {
        return Err(AppError::Upstream("The site did not return an HLS playlist".into()));
    }
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let variants: Vec<_> =
        lines.iter().filter_map(|l| l.strip_prefix("#EXT-X-STREAM-INF:")).map(attributes).collect();
    let is_master = !variants.is_empty();
    let mut keep = keep_variants(&variants, audience).into_iter();

    let resolve = |uri: &str| {
        base.join(uri).map_err(|_| AppError::Upstream(format!("Bad address in playlist: {}", uri.chars().take(80).collect::<String>())))
    };
    let mut out = String::with_capacity(text.len());
    let (mut skip_uri, mut after_map) = (false, false);

    for line in lines {
        if line.starts_with("#EXT-X-STREAM-INF:") {
            skip_uri = keep.next() == Some(false);
            if skip_uri {
                continue;
            }
            out.push_str(line);
        } else if DROPPED_TAGS.iter().any(|t| line.starts_with(t)) {
            continue;
        } else if let Some(list) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = attributes(list);
            if is_drm(&attrs) {
                return Err(AppError::Unsupported(
                    "This stream is DRM-protected, which Rustflix does not support".into(),
                ));
            }
            match attr(&attrs, "URI") {
                // `data:` keys are self-contained.
                Some(uri) if !uri.starts_with("data:") => {
                    let new = link(Role::Key, &resolve(uri)?);
                    out.push_str(&replace_uri(line, &attrs, &new));
                }
                _ => out.push_str(line),
            }
        } else if let Some(list) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = attributes(list);
            after_map = true;
            match attr(&attrs, "URI") {
                Some(uri) => {
                    let new = link(Role::Segment("mp4"), &resolve(uri)?);
                    out.push_str(&replace_uri(line, &attrs, &new));
                }
                None => out.push_str(line),
            }
        } else if let Some(list) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = attributes(list);
            match attr(&attrs, "URI") {
                Some(uri) => {
                    let new = link(Role::Playlist, &resolve(uri)?);
                    out.push_str(&replace_uri(line, &attrs, &new));
                }
                None => out.push_str(line),
            }
        } else if line.starts_with('#') {
            out.push_str(line);
        } else {
            if std::mem::take(&mut skip_uri) {
                continue;
            }
            let url = resolve(line)?;
            let role = if is_master { Role::Playlist } else { Role::Segment(segment_ext(&url, after_map)) };
            out.push_str(&link(role, &url));
        }
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, audience: Audience) -> (String, Vec<(Role, String)>) {
        let base = Url::parse("https://cdn.example.com/v/show/master.m3u8?sig=1").unwrap();
        let mut seen: Vec<(Role, String)> = Vec::new();
        let out = rewrite(text, &base, audience, |role, url| {
            seen.push((role, url.to_string()));
            format!("/api/proxy/hls/T/{}", role.path(seen.len() - 1))
        })
        .unwrap();
        (out, seen)
    }

    #[test]
    fn master_playlist_variants_and_media() {
        let (out, seen) = run(
            "#EXTM3U\n#EXT-X-VERSION:4\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"English, stereo\",DEFAULT=YES,URI=\"audio/en.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=CLOSED-CAPTIONS,GROUP-ID=\"cc\",NAME=\"CC\",INSTREAM-ID=\"CC1\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=1280x720,CODECS=\"avc1.4d401f,mp4a.40.2\",AUDIO=\"a\"\n\
             720/index.m3u8?t=a,b\n\
             #EXT-X-STREAM-INF:BANDWIDTH=300000\n\
             //other.example.net/360.m3u8\n",
            Audience::Ipad,
        );
        assert!(out.contains("NAME=\"English, stereo\",DEFAULT=YES,URI=\"/api/proxy/hls/T/p/0.m3u8\""), "{out}");
        assert!(out.contains("INSTREAM-ID=\"CC1\"\n"));
        assert_eq!(
            seen,
            vec![
                (Role::Playlist, "https://cdn.example.com/v/show/audio/en.m3u8".into()),
                (Role::Playlist, "https://cdn.example.com/v/show/720/index.m3u8?t=a,b".into()),
                (Role::Playlist, "https://other.example.net/360.m3u8".into()),
            ]
        );
        assert!(!out.contains("example."), "no upstream address may leak: {out}");
    }

    #[test]
    fn media_playlist_keys_map_and_segments() {
        let (out, seen) = run(
            "\u{feff}#EXTM3U\r\n#EXT-X-TARGETDURATION:6\r\n\
             #EXT-X-KEY:METHOD=AES-128,URI=\"/keys/1?x=1,2\",IV=0x01\r\n\
             #EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"720@0\"\r\n\
             #EXTINF:6.0,Title, with comma\r\n#EXT-X-BYTERANGE:100@720\r\nseg-1\r\n\
             #EXT-X-KEY:METHOD=NONE\r\n#EXTINF:6.0,\r\nhttps://cdn2.example.com/a.ts?e=.jpg\r\n#EXT-X-ENDLIST\r\n",
            Audience::Ipad,
        );
        assert!(out.contains("#EXT-X-KEY:METHOD=AES-128,URI=\"/api/proxy/hls/T/k/0.key\",IV=0x01\n"), "{out}");
        assert!(out.contains("#EXT-X-MAP:URI=\"/api/proxy/hls/T/s/1.mp4\",BYTERANGE=\"720@0\"\n"));
        assert!(out.contains("#EXT-X-BYTERANGE:100@720\n/api/proxy/hls/T/s/2.m4s\n"));
        assert!(out.contains("#EXT-X-KEY:METHOD=NONE\n"));
        assert!(out.contains("/api/proxy/hls/T/s/3.ts\n#EXT-X-ENDLIST\n"));
        assert_eq!(seen[0].1, "https://cdn.example.com/keys/1?x=1,2");
        assert_eq!(seen[2].1, "https://cdn.example.com/v/show/seg-1");
    }

    #[test]
    fn variants_the_ipad_cannot_decode_are_dropped() {
        let text = "#EXTM3U\n\
            #EXT-X-STREAM-INF:BANDWIDTH=9,RESOLUTION=3840x2160,CODECS=\"avc1.640033\"\n4k.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=8,RESOLUTION=1920x1080,CODECS=\"hvc1.1.6.L120\"\nhevc.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=7,RESOLUTION=1920x1080,FRAME-RATE=60\n1080p60.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=6,RESOLUTION=1920x1080,FRAME-RATE=29.970\n1080p30.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=5,RESOLUTION=1280x720,FRAME-RATE=60\n720p60.m3u8\n";
        let names = |v: Vec<(Role, String)>| -> Vec<String> {
            v.into_iter().map(|(_, u)| u.rsplit('/').next().unwrap().to_string()).collect()
        };
        assert_eq!(names(run(text, Audience::Ipad).1), ["1080p30.m3u8", "720p60.m3u8"]);
        assert_eq!(names(run(text, Audience::Transcoder).1), ["hevc.m3u8"], "the transcoder takes the best up to 1080p");

        // Only undecodable variants: keep them, so the transcoder and the error message have something to work with.
        let only = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8,CODECS=\"hvc1.1\"\nhevc.m3u8\n";
        assert_eq!(names(run(only, Audience::Ipad).1), ["hevc.m3u8"]);
    }

    #[test]
    fn low_latency_tags_are_removed() {
        let (out, seen) = run(
            "#EXTM3U\n#EXT-X-PART-INF:PART-TARGET=0.3\n#EXTINF:4,\na.ts\n#EXT-X-PART:DURATION=0.3,URI=\"p.ts\"\n\
             #EXT-X-PRELOAD-HINT:TYPE=PART,URI=\"q.ts\"\n",
            Audience::Ipad,
        );
        assert_eq!(seen.len(), 1);
        assert_eq!(out, "#EXTM3U\n#EXTINF:4,\n/api/proxy/hls/T/s/0.ts\n");
    }

    #[test]
    fn drm_is_refused_and_junk_is_an_error() {
        let base = Url::parse("https://a.test/x.m3u8").unwrap();
        for key in [
            "METHOD=SAMPLE-AES,URI=\"skd://k\",KEYFORMAT=\"com.apple.streamingkeydelivery\"",
            "METHOD=SAMPLE-AES-CTR,URI=\"data:text/plain;base64,AA\",KEYFORMAT=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\"",
        ] {
            let r = rewrite(&format!("#EXTM3U\n#EXT-X-KEY:{key}\n#EXTINF:4,\na.ts\n"), &base, Audience::Ipad, |_, _| String::new());
            assert!(matches!(r, Err(AppError::Unsupported(_))), "{key}");
        }
        assert!(matches!(rewrite("<html>", &base, Audience::Ipad, |_, _| String::new()), Err(AppError::Upstream(_))));
    }
}
