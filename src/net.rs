//! Outbound HTTP with SSRF protection, plus the inbound LAN-only guard.
//!
//! Outbound requests are checked three times: the URL itself, every redirect hop, and the addresses the
//! host name resolves to. The last one matters because a public name can point at `192.168.x.x`.

use crate::{
    error::{AppError, Result},
    state::App,
};
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use futures::StreamExt;
use reqwest::{
    Client,
    dns::{Addrs, Name, Resolve, Resolving},
    redirect,
};
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use url::{Host, Url};

/// Ordinary desktop browser identity; a connection's own `User-Agent` header replaces it.
pub const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

fn v4_is_private(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || a == 0
        || (a == 100 && (64..128).contains(&b)) // carrier-grade NAT
        || (a == 192 && b == 0 && ip.octets()[2] == 0)
        || (a == 198 && (b == 18 || b == 19)) // benchmarking
        || a >= 240
}

fn v6_is_private(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return v4_is_private(v4);
    }
    let s = ip.segments();
    let embedded = |hi: u16, lo: u16| {
        let ([a, b], [c, d]) = (hi.to_be_bytes(), lo.to_be_bytes());
        v4_is_private(Ipv4Addr::new(a, b, c, d))
    };
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // unique local
        || (s[0] & 0xffc0) == 0xfe80 // link local
        || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
        || (s[0] == 0x0064 && s[1] == 0xff9b && embedded(s[6], s[7])) // NAT64
        || (s[0] == 0x2002 && embedded(s[1], s[2])) // 6to4
        || (s[..6] == [0; 6] && embedded(s[6], s[7])) // deprecated IPv4-compatible
}

/// Anything that is not a normal public Internet address.
pub fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_is_private(v4),
        IpAddr::V6(v6) => v6_is_private(v6),
    }
}

/// Validates a URL before it is requested on the user's behalf.
pub fn check_url(url: &Url, allow_private: bool) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::BadRequest(format!("Only http and https addresses are allowed, not {}:", url.scheme())));
    }
    let blocked = match url.host() {
        None => return Err(AppError::BadRequest("The address has no host name".into())),
        Some(Host::Ipv4(ip)) => is_private_ip(ip.into()),
        Some(Host::Ipv6(ip)) => is_private_ip(ip.into()),
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_lowercase();
            d == "localhost"
                || [".localhost", ".local", ".internal", ".lan", ".home.arpa"].iter().any(|s| d.ends_with(s))
        }
    };
    if blocked && !allow_private {
        return Err(AppError::Forbidden(
            "This address is inside your own network. Turn on \"Allow LAN addresses\" for the connection to use it.".into(),
        ));
    }
    Ok(())
}

pub fn parse_url(raw: &str, allow_private: bool) -> Result<Url> {
    let url = Url::parse(raw.trim()).map_err(|_| AppError::BadRequest(format!("Not a valid address: {raw}")))?;
    check_url(&url, allow_private)?;
    Ok(url)
}

struct PublicOnlyResolver;

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let found: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let public: Vec<SocketAddr> = found.into_iter().filter(|a| !is_private_ip(a.ip())).collect();
            if public.is_empty() {
                return Err(format!("{host} does not resolve to a public address").into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

/// Encrypted connections without help from Java, checked against Mozilla's list of certificate authorities. That also
/// works on old phones, whose own list is out of date.
#[cfg(target_os = "android")]
fn android_tls() -> Result<rustls::ClientConfig> {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    // `ring` is marked as outdated for its missing post-quantum methods. The alternative does not build for every phone.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| AppError::Internal(format!("TLS: {e}")))?;
    Ok(config.with_root_certificates(roots).with_no_client_auth())
}

/// Hands out one HTTP client per connection, so every connection has its own cookie jar.
#[derive(Default)]
pub struct HttpPool {
    clients: Mutex<HashMap<(String, bool), Client>>,
}

impl HttpPool {
    pub fn client(&self, key: &str, allow_private: bool) -> Result<Client> {
        let mut map = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(c) = map.get(&(key.to_string(), allow_private)) {
            return Ok(c.clone());
        }
        let policy = redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() > 10 {
                return attempt.error("too many redirects");
            }
            match check_url(attempt.url(), allow_private) {
                Ok(()) => attempt.follow(),
                Err(e) => attempt.error(e),
            }
        });
        let mut builder = Client::builder()
            .user_agent(DEFAULT_USER_AGENT)
            .cookie_store(true)
            .redirect(policy)
            // A system proxy would resolve names itself and skip the address check.
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30));
        if !allow_private {
            builder = builder.dns_resolver(Arc::new(PublicOnlyResolver));
        }
        #[cfg(target_os = "android")]
        {
            builder = builder.tls_backend_preconfigured(android_tls()?);
        }
        let client = builder.build().map_err(|e| AppError::Internal(format!("HTTP client: {e}")))?;
        map.insert((key.to_string(), allow_private), client.clone());
        Ok(client)
    }

    /// Drops a connection's client together with its cookies.
    pub fn forget(&self, key: &str) {
        self.clients.lock().unwrap_or_else(PoisonError::into_inner).retain(|(k, _), _| k != key);
    }
}

/// Reads a body up to `limit` bytes; anything longer is an error rather than a memory spike.
pub async fn read_limited(resp: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    read_rest(Vec::new(), resp, limit).await
}

/// The same for a body whose beginning has already been read.
pub async fn read_rest(mut out: Vec<u8>, resp: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    if resp.content_length().is_some_and(|l| l > limit as u64) {
        return Err(AppError::Upstream("The response is too large".into()));
    }
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if out.len() + chunk.len() > limit {
            return Err(AppError::Upstream("The response is too large".into()));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// Host name without the port, lower-cased, brackets removed.
fn host_only(host: &str) -> String {
    let h = host.trim();
    let h = match h.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(rest),
        None => match h.rsplit_once(':') {
            Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
            _ => h,
        },
    };
    h.to_lowercase()
}

/// Names a browser on this LAN would legitimately use. A public domain in `Host` means DNS rebinding.
fn host_is_local(host: &str) -> bool {
    let h = host_only(host);
    h.parse::<IpAddr>().is_ok() || !h.contains('.') || h.ends_with(".local") || h.ends_with(".lan") || h.ends_with(".home")
}

fn peer_is_lan(ip: IpAddr) -> bool {
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        IpAddr::V4(_) => ip,
    };
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00 || (v6.segments()[0] & 0xffc0) == 0xfe80,
    }
}

pub fn peer_ip(req: &Request) -> Option<IpAddr> {
    req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip())
}

/// Marks requests made on the PC itself; only those may change security-sensitive settings.
#[derive(Debug, Clone, Copy)]
pub struct FromThisPc(pub bool);

/// Rejects non-LAN clients, DNS rebinding, and cross-site writes from pages open in a browser on the LAN.
pub async fn lan_guard(State(app): State<App>, mut req: Request, next: Next) -> Response {
    let peer = peer_ip(&req);
    let remote_ok = app.remote_access();
    if !remote_ok && peer.is_some_and(|ip| !peer_is_lan(ip)) {
        return AppError::Forbidden("Rustflix only answers devices on your home network".into()).into_response();
    }
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default().to_string();
    if !remote_ok && !host.is_empty() && !host_is_local(&host) {
        return AppError::Forbidden("Open Rustflix by its LAN address".into()).into_response();
    }
    if !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        let origin = req.headers().get(header::ORIGIN).and_then(|h| h.to_str().ok());
        let same = origin.is_none_or(|o| o.split_once("://").is_some_and(|(_, h)| h.eq_ignore_ascii_case(&host)));
        if !same {
            return AppError::Forbidden("Cross-site request blocked".into()).into_response();
        }
    }
    let local = peer.is_none_or(|ip| match ip {
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v| v.is_loopback()),
        IpAddr::V4(v4) => v4.is_loopback(),
    });
    req.extensions_mut().insert(FromThisPc(local));
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_recognised() {
        for ip in [
            "127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "0.0.0.0", "100.64.0.1", "::1",
            "fe80::1", "fd00::1", "::ffff:192.168.0.1", "64:ff9b::a00:1", "2002:c0a8:0101::", "::127.0.0.1", "224.0.0.1",
        ] {
            assert!(is_private_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "172.32.0.1", "100.128.0.1", "2606:4700::1111", "::ffff:8.8.8.8"] {
            assert!(!is_private_ip(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn url_guard() {
        for bad in [
            "http://127.0.0.1/", "http://localhost:8080/", "http://[::1]/", "http://192.168.1.1/x", "http://2130706433/",
            "http://0x7f.1/", "http://169.254.169.254/latest", "http://router.local/", "http://LOCALHOST./",
        ] {
            assert!(parse_url(bad, false).is_err(), "{bad}");
            assert!(parse_url(bad, true).is_ok(), "{bad}");
        }
        for never in ["file:///etc/passwd", "ftp://a.test/", "javascript:alert(1)", "nonsense"] {
            assert!(parse_url(never, true).is_err(), "{never}");
        }
        assert!(parse_url("https://example.com/a", false).is_ok());
    }

    #[tokio::test]
    async fn names_that_resolve_to_private_addresses_are_refused() {
        let r = PublicOnlyResolver.resolve("localhost".parse().unwrap()).await;
        assert!(r.is_err());
    }

    #[test]
    fn host_header_checks() {
        for ok in ["192.168.1.5:8080", "localhost:8080", "rustflix.local:8080", "[::1]:8080", "DESKTOP-1:8080"] {
            assert!(host_is_local(ok), "{ok}");
        }
        assert!(!host_is_local("evil.example.com:8080"));
    }

    #[test]
    fn lan_peers() {
        assert!(peer_is_lan("192.168.31.4".parse().unwrap()));
        assert!(peer_is_lan("::ffff:10.0.0.2".parse().unwrap()));
        assert!(!peer_is_lan("8.8.8.8".parse().unwrap()));
        assert!(!peer_is_lan("2606:4700::1".parse().unwrap()));
    }
}
