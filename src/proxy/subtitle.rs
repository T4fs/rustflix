//! `GET /api/proxy/subtitle?token=...`: SRT and WebVTT in any common encoding become UTF-8 WebVTT.

use crate::{
    api::embedded_subtitle,
    error::{AppError, Result},
    media::ffmpeg,
    net::read_limited,
    proxy::{
        fetch,
        registry::{Kind, Target},
    },
    state::App,
};
use axum::{
    body::Body,
    extract::{Query, State},
    http::{HeaderMap, header},
    response::Response,
};
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

const MAX_BYTES: usize = 10 * 1024 * 1024;

/// Decodes by BOM, then as UTF-8, then as Windows-1252 (the usual encoding of old `.srt` files).
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    std::str::from_utf8(bytes).map_or_else(|_| encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(), str::to_string)
}

static TIMING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:(\d{1,3}):)?(\d{1,2}):(\d{1,2})[,.](\d{1,3})\s*-->\s*(?:(\d{1,3}):)?(\d{1,2}):(\d{1,2})[,.](\d{1,3})(.*)$")
        .expect("valid pattern")
});
/// `{\an8}` positioning and `<font>` tags mean nothing in WebVTT and would be shown as text.
static MARKUP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\{\\[^}]*\}|</?font[^>]*>").expect("valid pattern"));

fn vtt_timing(line: &str) -> Option<String> {
    let c = TIMING.captures(line)?;
    let num = |i: usize| c.get(i).map_or(0, |m| m.as_str().parse::<u32>().unwrap_or(0));
    // "5" means 500 ms, "50" means 500 ms.
    let ms = |i: usize| format!("{:0<3}", &c[i]);
    Some(format!(
        "{:02}:{:02}:{:02}.{} --> {:02}:{:02}:{:02}.{}",
        num(1), num(2), num(3), ms(4), num(5), num(6), num(7), ms(8)
    ))
}

/// Converts SRT to WebVTT. Text that already is WebVTT is returned unchanged apart from line endings.
pub fn to_vtt(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    if text.trim_start().starts_with("WEBVTT") {
        return text.trim_start().to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    let timings: Vec<(usize, String)> =
        lines.iter().enumerate().filter_map(|(i, l)| vtt_timing(l).map(|t| (i, t))).collect();
    let mut out = String::with_capacity(text.len() + 16);
    out.push_str("WEBVTT\n\n");
    for (n, (at, timing)) in timings.iter().enumerate() {
        let mut end = timings.get(n + 1).map_or(lines.len(), |(next, _)| *next);
        // The line right before the next timing is its cue number.
        if n + 1 < timings.len() && end > at + 1 {
            let number = lines[end - 1].trim();
            if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
                end -= 1;
            }
        }
        // Blank lines end a WebVTT cue, so they cannot stay inside the text.
        let body: Vec<String> = lines[at + 1..end]
            .iter()
            .map(|l| MARKUP.replace_all(l.trim_end(), "").replace("-->", "→"))
            .filter(|l| !l.trim().is_empty())
            .collect();
        if !body.is_empty() {
            out.push_str(timing);
            out.push('\n');
            out.push_str(&body.join("\n"));
            out.push_str("\n\n");
        }
    }
    out
}

pub fn vtt_response(vtt: String) -> Result<Response> {
    Response::builder()
        .header(header::CONTENT_TYPE, "text/vtt; charset=utf-8")
        .header(header::CONTENT_LENGTH, vtt.len())
        .header(header::CACHE_CONTROL, "private, max-age=3600")
        .body(Body::from(vtt))
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[derive(Deserialize)]
pub struct SubtitleQuery {
    token: String,
}

pub async fn handler(State(app): State<App>, Query(q): Query<SubtitleQuery>) -> Result<Response> {
    let stream = app.streams.get(&q.token)?;
    if stream.kind != Kind::Subtitle {
        return Err(AppError::BadRequest("This token is not a subtitle".into()));
    }
    let (bytes, name) = match &stream.target {
        Target::Embedded { video, index } => return vtt_response(embedded_subtitle(&app, video, *index).await?),
        Target::File(path) => (tokio::fs::read(path).await?, path.to_string_lossy().to_lowercase()),
        Target::Remote(r) => {
            let resp = fetch::get(&app, r, &r.url, &HeaderMap::new()).await?;
            (read_limited(resp, MAX_BYTES).await?, r.url.path().to_lowercase())
        }
    };
    let text = decode_text(&bytes);
    let is_ass = name.ends_with(".ass") || name.ends_with(".ssa") || text.trim_start().starts_with("[Script Info]");
    let vtt = if is_ass { ffmpeg::ass_to_vtt(&app, &text).await? } else { to_vtt(&text) };
    vtt_response(vtt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_to_vtt() {
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500 X1:100\r\n{\\an8}<i>Hello</i>, you\r\n\r\nsecond line\r\n\r\n\
                   2\r\n0:1:2,5 --> 0:1:3,050\r\n<font color=\"#fff\">1984</font>\r\n42\r\n\r\n3\r\n01:00:00,000 --> 01:00:01,000\r\n\r\n";
        assert_eq!(
            to_vtt(srt),
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\n<i>Hello</i>, you\nsecond line\n\n\
             00:01:02.500 --> 00:01:03.050\n1984\n42\n\n"
        );
    }

    #[test]
    fn vtt_passes_through() {
        let vtt = "\u{feff}WEBVTT\r\n\r\n00:01.000 --> 00:02.000\r\nHi\r\n";
        assert_eq!(to_vtt(vtt), "WEBVTT\n\n00:01.000 --> 00:02.000\nHi\n");
    }

    #[test]
    fn encodings() {
        assert_eq!(decode_text(b"caf\xe9"), "café");
        assert_eq!(decode_text("café".as_bytes()), "café");
        assert_eq!(decode_text(b"\xff\xfeh\x00i\x00"), "hi");
    }
}
