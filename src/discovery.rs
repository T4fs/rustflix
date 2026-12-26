//! Finding the address other devices should use, and announcing `rustflix.local`.

use crate::{
    nearby::{self, Peer},
    state::App,
};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use tracing::{debug, warn};

/// The address other devices should use, or `None` without a network they could be in.
///
/// Connecting a UDP socket sends nothing; it only asks the system which network card it would use, which skips virtual
/// adapters of VPNs and virtual machines. On a phone the answer may be the mobile network, where nobody else is, so there
/// only Wi-Fi, the phone's own hotspot and cables count.
pub fn lan_ip() -> Option<IpAddr> {
    if cfg!(target_os = "android") {
        return local_ip_address::list_afinet_netifas().ok().and_then(home_address);
    }
    let routed = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect((Ipv4Addr::new(8, 8, 8, 8), 53)).map(|()| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip())
        .ok();
    routed.filter(|ip| !ip.is_unspecified() && !ip.is_loopback()).or_else(|| local_ip_address::local_ip().ok())
}

/// Picks Wi-Fi before the hotspot before cables from the names Android gives its network interfaces.
fn home_address(all: Vec<(String, IpAddr)>) -> Option<IpAddr> {
    const KINDS: [&[&str]; 3] = [&["wlan"], &["ap", "swlan", "softap", "wifi", "p2p"], &["eth", "usb", "rndis", "ncm", "bt-pan"]];
    let rank = |name: &str| KINDS.iter().position(|names| names.iter().any(|n| name.starts_with(n)));
    all.into_iter()
        .filter(|(_, ip)| matches!(ip, IpAddr::V4(v4) if v4.is_private()))
        .filter_map(|(name, ip)| Some((rank(&name)?, ip)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, ip)| ip)
}

/// Keeps `rustflix.local` announced until dropped.
pub struct Mdns {
    daemon: ServiceDaemon,
}

impl Mdns {
    pub fn announce(ip: Option<IpAddr>, port: u16) -> Option<Self> {
        let start = || -> Result<Self, mdns_sd::Error> {
            let daemon = ServiceDaemon::new()?;
            let info: &[(&str, &str)] = &[("path", "/")];
            // A phone changes networks all the time, so there the address is kept up to date.
            let service = match ip {
                Some(ip) if !cfg!(target_os = "android") => ServiceInfo::new("_http._tcp.local.", "Rustflix", "rustflix.local.", ip, port, info)?,
                _ => ServiceInfo::new("_http._tcp.local.", "Rustflix", "rustflix.local.", "", port, info)?.enable_addr_auto(),
            };
            daemon.register(service)?;
            Ok(Self { daemon })
        };
        if ip.is_none() && !cfg!(target_os = "android") {
            return None;
        }
        start().inspect_err(|e| warn!("rustflix.local is not available: {e}")).ok()
    }

    /// Announces this Rustflix to the others in the network and keeps the list of them up to date.
    pub fn meet(&self, app: &App, ip: Option<IpAddr>, port: u16) {
        let me = nearby::own_id(app);
        let start = || -> Result<_, mdns_sd::Error> {
            let info = [("id", me.as_str())];
            let host = format!("rustflix-{me}.local.");
            let service = match ip {
                Some(ip) if !cfg!(target_os = "android") => ServiceInfo::new(nearby::SERVICE, &me, &host, ip, port, &info[..])?,
                _ => ServiceInfo::new(nearby::SERVICE, &me, &host, "", port, &info[..])?.enable_addr_auto(),
            };
            self.daemon.register(service)?;
            self.daemon.browse(nearby::SERVICE)
        };
        let events = match start() {
            Ok(e) => e,
            Err(e) => return debug!("Other Rustflixes cannot be found: {e}"),
        };
        let app = app.clone();
        tokio::spawn(async move {
            while let Ok(event) = events.recv_async().await {
                match event {
                    ServiceEvent::ServiceResolved(s) => {
                        let address = s.get_addresses_v4().into_iter().find(Ipv4Addr::is_private);
                        if let (Some(ip), Some(id)) = (address, s.get_property_val_str("id")) {
                            app.peers().insert(s.get_fullname().to_string(), Peer { id: id.to_string(), address: SocketAddr::new(ip.into(), s.get_port()) });
                        }
                    }
                    ServiceEvent::ServiceRemoved(_, name) => {
                        app.peers().remove(&name);
                    }
                    _ => {}
                }
            }
        });
    }

    pub fn stop(&self) {
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_offer_wifi_or_their_hotspot() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let pick = |list: &[(&str, &str)]| home_address(list.iter().map(|(n, a)| (n.to_string(), ip(a))).collect());
        assert_eq!(pick(&[("lo", "127.0.0.1"), ("rmnet_data0", "10.42.1.7"), ("ap0", "192.168.43.1"), ("wlan0", "192.168.1.20")]), Some(ip("192.168.1.20")));
        assert_eq!(pick(&[("rmnet_data0", "10.42.1.7"), ("swlan0", "192.168.43.1"), ("wlan0", "fe80::1")]), Some(ip("192.168.43.1")));
        assert_eq!(pick(&[("rmnet_data0", "10.42.1.7"), ("tun0", "10.8.0.2")]), None);
    }
}
