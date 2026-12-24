//! Finding this PC's LAN address and announcing `rustflix.local`.

use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use tracing::warn;

/// The address other devices should use. Connecting a UDP socket sends nothing; it only asks the system which
/// network card it would use, which skips virtual adapters of VPNs and virtual machines.
pub fn lan_ip() -> Option<IpAddr> {
    let routed = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect((Ipv4Addr::new(8, 8, 8, 8), 53)).map(|()| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip())
        .ok();
    routed.filter(|ip| !ip.is_unspecified() && !ip.is_loopback()).or_else(|| local_ip_address::local_ip().ok())
}

/// Keeps `rustflix.local` announced until dropped.
pub struct Mdns {
    daemon: ServiceDaemon,
}

impl Mdns {
    pub fn announce(ip: IpAddr, port: u16) -> Option<Self> {
        let start = || -> Result<Self, mdns_sd::Error> {
            let daemon = ServiceDaemon::new()?;
            let service = ServiceInfo::new("_http._tcp.local.", "Rustflix", "rustflix.local.", ip, port, &[("path", "/")][..])?;
            daemon.register(service)?;
            Ok(Self { daemon })
        };
        start().inspect_err(|e| warn!("rustflix.local is not available: {e}")).ok()
    }

    pub fn stop(&self) {
        let _ = self.daemon.shutdown();
    }
}
