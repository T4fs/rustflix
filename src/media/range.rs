//! Local files over HTTP with single-range support. Adapted from mensonones/rustyfin (MIT).

use crate::error::{AppError, Result};
use axum::{
    body::Body,
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use std::{io::SeekFrom, path::Path, time::UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

#[derive(Debug, PartialEq, Eq)]
enum RangeResult {
    Satisfiable(u64, u64),
    NotSatisfiable,
    /// Malformed or multi-range: RFC 9110 allows answering with the whole file.
    Ignore,
}

fn parse_range(value: &str, total: u64) -> RangeResult {
    let Some(spec) = value.trim().strip_prefix("bytes=") else { return RangeResult::Ignore };
    if spec.contains(',') {
        return RangeResult::Ignore;
    }
    let Some((a, b)) = spec.split_once('-') else { return RangeResult::Ignore };
    let (a, b) = (a.trim(), b.trim());
    if total == 0 {
        return RangeResult::NotSatisfiable;
    }
    let (start, end) = if a.is_empty() {
        match b.parse::<u64>() {
            Ok(0) => return RangeResult::NotSatisfiable,
            Ok(len) => (total.saturating_sub(len), total - 1),
            Err(_) => return RangeResult::Ignore,
        }
    } else {
        let Ok(start) = a.parse::<u64>() else { return RangeResult::Ignore };
        let end = match b {
            "" => total - 1,
            b => match b.parse::<u64>() {
                Ok(e) if e >= start => e,
                _ => return RangeResult::Ignore,
            },
        };
        (start, end)
    };
    if start >= total { RangeResult::NotSatisfiable } else { RangeResult::Satisfiable(start, end.min(total - 1)) }
}

pub fn mime_for_file(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "ts" | "m2ts" => "video/mp2t",
        _ => "application/octet-stream",
    }
}

pub async fn serve_file(path: &Path, headers: &HeaderMap) -> Result<Response> {
    let mut file = tokio::fs::File::open(path).await?;
    let meta = file.metadata().await?;
    let total = meta.len();
    let mtime = meta.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let etag = format!("\"{total:x}-{mtime:x}\"");
    let internal = |e: axum::http::Error| AppError::Internal(e.to_string());

    // A stale If-Range means the file changed: send all of it.
    let fresh = headers.get(header::IF_RANGE).and_then(|h| h.to_str().ok()).is_none_or(|v| v.trim() == etag);
    let range = headers
        .get(header::RANGE)
        .and_then(|h| h.to_str().ok())
        .filter(|_| fresh)
        .map_or(RangeResult::Ignore, |r| parse_range(r, total));

    let base = Response::builder().header(header::ACCEPT_RANGES, "bytes").header(header::ETAG, &etag);
    match range {
        RangeResult::Satisfiable(start, end) => {
            let len = end - start + 1;
            file.seek(SeekFrom::Start(start)).await?;
            base.status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, mime_for_file(path))
                .header(header::CONTENT_LENGTH, len)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                .body(Body::from_stream(ReaderStream::with_capacity(file.take(len), 256 * 1024)))
                .map_err(internal)
        }
        RangeResult::NotSatisfiable => base
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{total}"))
            .body(Body::empty())
            .map_err(internal),
        RangeResult::Ignore => base
            .header(header::CONTENT_TYPE, mime_for_file(path))
            .header(header::CONTENT_LENGTH, total)
            .body(Body::from_stream(ReaderStream::with_capacity(file, 256 * 1024)))
            .map_err(internal),
    }
}

#[cfg(test)]
mod tests {
    use super::{RangeResult::*, *};

    #[test]
    fn ranges() {
        for (value, expected) in [
            ("bytes=0-1", Satisfiable(0, 1)),
            ("bytes=900-", Satisfiable(900, 999)),
            ("bytes=-100", Satisfiable(900, 999)),
            ("bytes=-5000", Satisfiable(0, 999)),
            ("bytes=500-9999", Satisfiable(500, 999)),
            ("bytes=1000-", NotSatisfiable),
            ("bytes=-0", NotSatisfiable),
            ("bytes=10-5", Ignore),
            ("bytes=0-1,5-9", Ignore),
            ("items=0-1", Ignore),
            ("bytes=abc-", Ignore),
        ] {
            assert_eq!(parse_range(value, 1000), expected, "{value}");
        }
        assert_eq!(parse_range("bytes=0-1", 0), NotSatisfiable);
    }
}
