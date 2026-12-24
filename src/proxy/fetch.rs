//! Upstream requests on behalf of a stream, and range-aware forwarding to the player.

use crate::{
    error::{AppError, Result},
    net::check_url,
    proxy::registry::Remote,
    state::App,
};
use axum::{
    body::Body,
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use futures::{Stream, StreamExt};
use url::Url;

/// Headers that describe one particular connection and must not be replayed.
const NOT_REPLAYED: &[&str] = &[
    "host", "connection", "content-length", "content-type", "accept-encoding", "range", "if-range", "if-none-match",
    "if-modified-since", "transfer-encoding", "te", "upgrade", "upgrade-insecure-requests", "keep-alive",
    "proxy-authorization", "proxy-connection", "priority", "cache-control", "pragma",
];

/// Keeps what a CDN may check (`Referer`, `Origin`, `User-Agent`, `Cookie`, custom headers) and drops the rest.
pub fn clean_headers(headers: impl IntoIterator<Item = (String, String)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, v) in headers {
        let key = k.trim().to_ascii_lowercase();
        let valid = header::HeaderName::from_bytes(key.as_bytes()).is_ok() && header::HeaderValue::from_str(&v).is_ok();
        if !valid || v.is_empty() || NOT_REPLAYED.contains(&key.as_str()) || key.starts_with("sec-") {
            continue;
        }
        match out.iter_mut().find(|(o, _)| *o == key) {
            Some(existing) => existing.1 = v,
            None => out.push((key, v)),
        }
    }
    out
}

/// `Cookie` and `Authorization` belong to one host and are not sent to other CDNs a playlist mentions.
pub fn headers_for<'a>(headers: &'a [(String, String)], owner: &Url, url: &Url) -> impl Iterator<Item = (&'a str, &'a str)> {
    let same = owner.host_str() == url.host_str();
    headers
        .iter()
        .filter(move |(k, _)| same || !(k.eq_ignore_ascii_case("cookie") || k.eq_ignore_ascii_case("authorization")))
        .map(|(k, v)| (k.as_str(), v.as_str()))
}

pub async fn get(app: &App, remote: &Remote, url: &Url, player: &HeaderMap) -> Result<reqwest::Response> {
    check_url(url, remote.allow_private)?;
    // Compressed bodies would break byte ranges.
    let mut req = app
        .http
        .client(&remote.client_key, remote.allow_private)?
        .get(url.clone())
        .header(header::ACCEPT_ENCODING, "identity");
    for (k, v) in headers_for(&remote.headers, &remote.url, url) {
        req = req.header(k, v);
    }
    if let Some(range) = player.get(header::RANGE) {
        req = req.header(header::RANGE, range);
    }
    let resp = req.send().await?;
    match resp.status() {
        s if s.is_success() || s == StatusCode::RANGE_NOT_SATISFIABLE => Ok(resp),
        s @ (StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
            Err(AppError::Upstream(format!("The site refused this request ({}). The link may have expired.", s.as_u16())))
        }
        s => Err(AppError::Upstream(format!("The site answered with an error ({})", s.as_u16()))),
    }
}

/// `(start, end)` of a single `bytes=` range; `end` is inclusive and optional.
fn simple_range(headers: &HeaderMap) -> Option<(u64, Option<u64>)> {
    let spec = headers.get(header::RANGE)?.to_str().ok()?.trim().strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    let start = a.trim().parse().ok()?;
    let end = if b.trim().is_empty() { None } else { Some(b.trim().parse().ok()?) };
    end.is_none_or(|e| e >= start).then_some((start, end))
}

/// Cuts `[skip, skip + take)` out of a byte stream.
fn slice_stream<E>(
    body: impl Stream<Item = std::result::Result<bytes::Bytes, E>>,
    skip: u64,
    take: u64,
) -> impl Stream<Item = std::result::Result<bytes::Bytes, E>> {
    body.scan((skip, take), |(skip, take), chunk| {
        let out = match chunk {
            _ if *take == 0 => None,
            Err(e) => Some(Err(e)),
            Ok(mut c) => {
                let drop = (*skip).min(c.len() as u64);
                *skip -= drop;
                let _ = c.split_to(drop as usize);
                c.truncate((*take).min(c.len() as u64) as usize);
                *take -= c.len() as u64;
                Some(Ok(c))
            }
        };
        futures::future::ready(out)
    })
}

/// Streams an upstream response to the player.
///
/// iOS refuses to play a file unless its `Range: bytes=0-1` probe gets a 206, so a server that ignores
/// ranges (answers 200) is adapted here by cutting the range out of the full body.
pub fn forward(resp: reqwest::Response, player: &HeaderMap, content_type: &str) -> Result<Response> {
    let mut status = resp.status();
    let upstream = resp.headers().clone();
    let copy = |name: header::HeaderName| upstream.get(&name).cloned();
    let mut out = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "private, max-age=3600");
    for name in [header::ETAG, header::LAST_MODIFIED] {
        if let Some(v) = copy(name.clone()) {
            out = out.header(name, v);
        }
    }
    let length: Option<u64> = copy(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()?.parse().ok());
    let body = resp.bytes_stream();
    let body = match (status, simple_range(player), length) {
        (StatusCode::OK, Some((start, end)), Some(total)) if total > 0 => {
            if start >= total {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                    .body(Body::empty())
                    .map_err(|e| AppError::Internal(e.to_string()));
            }
            let end = end.unwrap_or(total - 1).min(total - 1);
            let take = end - start + 1;
            status = StatusCode::PARTIAL_CONTENT;
            out = out
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                .header(header::CONTENT_LENGTH, take);
            Body::from_stream(slice_stream(body, start, take))
        }
        _ => {
            for name in [header::CONTENT_LENGTH, header::CONTENT_RANGE] {
                if let Some(v) = copy(name.clone()) {
                    out = out.header(name, v);
                }
            }
            Body::from_stream(body)
        }
    };
    out.status(status).body(body).map_err(|e| AppError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replayed_headers() {
        let h = clean_headers(
            [
                ("Referer", "https://a.test/"),
                ("Host", "a.test"),
                ("Range", "bytes=0-"),
                ("sec-ch-ua", "x"),
                ("X-Key", "1"),
                ("referer", "https://b.test/"),
                ("Bad Name", "x"),
                ("X-Injected", "a\r\nb: c"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string())),
        );
        assert_eq!(h, [("referer".to_string(), "https://b.test/".to_string()), ("x-key".into(), "1".into())]);
    }

    #[test]
    fn cookies_stay_on_their_host() {
        let h = vec![("cookie".to_string(), "s=1".to_string()), ("referer".into(), "https://a.test/".into())];
        let owner = Url::parse("https://a.test/x.m3u8").unwrap();
        let other = Url::parse("https://cdn.test/1.ts").unwrap();
        assert_eq!(headers_for(&h, &owner, &owner).count(), 2);
        assert_eq!(headers_for(&h, &owner, &other).collect::<Vec<_>>(), [("referer", "https://a.test/")]);
    }

    #[tokio::test]
    async fn slices_across_chunks() {
        let chunks = ["abc", "def", "ghi"].map(|s| Ok::<_, std::io::Error>(bytes::Bytes::from(s)));
        let got: Vec<u8> = slice_stream(futures::stream::iter(chunks), 2, 5)
            .map(|c| c.unwrap())
            .collect::<Vec<_>>()
            .await
            .concat();
        assert_eq!(got, b"cdefg");
    }
}
