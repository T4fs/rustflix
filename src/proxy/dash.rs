//! Minimal MPEG-DASH proxying. The iPad cannot play DASH, so only the transcoder reads these addresses.

use super::{
    MAX_PLAYLIST, fetch,
    registry::{Kind, Stream},
    text_response,
};
use crate::{
    error::{AppError, Result},
    net::read_limited,
    state::App,
};
use axum::{
    extract::{Path, RawQuery, State},
    http::HeaderMap,
    response::Response,
};
use regex::{Captures, Regex};
use std::sync::LazyLock;
use url::Url;

static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(<BaseURL[^>]*>\s*|\b(?:media|initialization|sourceURL)=")((?:https?:/)?/[^<"\s]+)"#).expect("valid pattern")
});

/// Replaces absolute addresses with `b/<id>/<rest>`, where `<id>` names the remote folder.
/// Relative addresses already resolve through the proxy path. Templates such as `$Number$` stay intact.
pub fn rewrite(xml: &str, base: &Url, mut folder: impl FnMut(&str) -> String) -> Result<String> {
    if !xml.contains("<MPD") {
        return Err(AppError::Upstream("The site did not return a DASH manifest".into()));
    }
    if xml.contains("<ContentProtection") {
        return Err(AppError::Unsupported("This stream is DRM-protected, which Rustflix does not support".into()));
    }
    Ok(ADDRESS
        .replace_all(xml, |c: &Captures| {
            let raw = &c[2];
            let absolute = if raw.starts_with("http") {
                raw.to_string()
            } else {
                let origin = base.origin().ascii_serialization();
                format!("{origin}/{}", raw.trim_start_matches('/'))
            };
            let fixed = absolute.find(['$', '?']).unwrap_or(absolute.len());
            let cut = absolute[..fixed].rfind('/').map_or(fixed, |i| i + 1);
            let (dir, rest) = absolute.split_at(cut);
            format!("{}{}{rest}", &c[1], folder(&dir.replace("&amp;", "&")))
        })
        .into_owned())
}

/// Resolves `rest` below `dir` and refuses anything that escapes to another host.
fn below(dir: &Url, rest: &str, query: Option<&str>) -> Result<Url> {
    let mut url = dir.join(&format!("./{rest}")).map_err(|_| AppError::BadRequest("Bad stream part".into()))?;
    if url.origin() != dir.origin() {
        return Err(AppError::Forbidden("Bad stream part".into()));
    }
    if query.is_some() {
        url.set_query(query);
    }
    Ok(url)
}

pub async fn handler(
    State(app): State<App>,
    Path((token, path)): Path<(String, String)>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response> {
    let stream = app.streams.get(&token)?;
    if stream.kind != Kind::Dash {
        return Err(AppError::BadRequest("This token is not a DASH stream".into()));
    }
    let remote = stream.remote()?;
    if path == "manifest.mpd" {
        return manifest(&app, &stream).await;
    }
    let url = match path.strip_prefix("b/").and_then(|p| p.split_once('/')) {
        Some((id, rest)) => {
            let id = id.parse().map_err(|_| AppError::NotFound("Unknown stream part".into()))?;
            below(&stream.url(id)?, rest, query.as_deref())?
        }
        None => below(&remote.url, &path, query.as_deref())?,
    };
    let resp = fetch::get(&app, remote, &url, &headers).await?;
    fetch::forward(resp, &headers, "video/mp4")
}

async fn manifest(app: &App, stream: &Stream) -> Result<Response> {
    let remote = stream.remote()?;
    let resp = fetch::get(app, remote, &remote.url, &HeaderMap::new()).await?;
    let base = resp.url().clone();
    let xml = String::from_utf8_lossy(&read_limited(resp, MAX_PLAYLIST).await?).into_owned();
    let out = rewrite(&xml, &base, |dir| format!("/api/proxy/dash/{}/b/{}/", stream.token, stream.intern(dir)))?;
    text_response(out, "application/dash+xml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_addresses_are_replaced_and_templates_kept() {
        let base = Url::parse("https://a.test/v/m.mpd").unwrap();
        let mut dirs = Vec::new();
        let out = rewrite(
            r#"<MPD xmlns="http://www.w3.org/ns"><BaseURL>https://cdn.test/x/</BaseURL><SegmentTemplate media="/s/$Number$.m4s?a=1&amp;b=2" initialization="init.mp4"/></MPD>"#,
            &base,
            |d| {
                dirs.push(d.to_string());
                format!("/P/{}/", dirs.len())
            },
        )
        .unwrap();
        assert!(out.contains("<BaseURL>/P/1/</BaseURL>"), "{out}");
        assert!(out.contains(r#"media="/P/2/$Number$.m4s?a=1&amp;b=2" initialization="init.mp4""#), "{out}");
        assert!(out.contains(r#"xmlns="http://www.w3.org/ns""#));
        assert_eq!(dirs, ["https://cdn.test/x/", "https://a.test/s/"]);
    }

    #[test]
    fn protected_manifests_are_refused() {
        let base = Url::parse("https://a.test/m.mpd").unwrap();
        let r = rewrite("<MPD><ContentProtection/></MPD>", &base, |_| String::new());
        assert!(matches!(r, Err(AppError::Unsupported(_))));
    }

    #[test]
    fn parts_cannot_escape_the_host() {
        let dir = Url::parse("https://a.test/v/").unwrap();
        assert_eq!(below(&dir, "1.m4s", Some("q=1")).unwrap().as_str(), "https://a.test/v/1.m4s?q=1");
        assert_eq!(below(&dir, "/evil.test/x", None).unwrap().host_str(), Some("a.test"));
        assert_eq!(below(&dir, "https://evil.test/x", None).unwrap().host_str(), Some("a.test"));
    }
}
