//! Which clients may connect: only those on a subnet directly connected to
//! the configured interface (read live from the kernel), loopback, and
//! explicitly configured extra networks. Checked before the TLS handshake.

use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr {
    pub addr: IpAddr,
    pub prefix: u8,
}

fn mask_v4(prefix: u8) -> u32 {
    if prefix == 0 { 0 } else { u32::MAX << (32 - prefix as u32) }
}

fn mask_v6(prefix: u8) -> u128 {
    if prefix == 0 { 0 } else { u128::MAX << (128 - prefix as u32) }
}

impl Cidr {
    pub fn parse(s: &str) -> Option<Cidr> {
        let (a, p) = s.split_once('/')?;
        let addr: IpAddr = a.trim().parse().ok()?;
        let prefix: u8 = p.trim().parse().ok()?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        (prefix <= max).then_some(Cidr { addr, prefix })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, normalize(ip)) {
            (IpAddr::V4(n), IpAddr::V4(i)) => {
                let m = mask_v4(self.prefix);
                u32::from(n) & m == u32::from(i) & m
            }
            (IpAddr::V6(n), IpAddr::V6(i)) => {
                let m = mask_v6(self.prefix);
                u128::from(n) & m == u128::from(i) & m
            }
            _ => false,
        }
    }
}

/// Map IPv4-mapped IPv6 addresses (from a dual-stack socket) to IPv4.
pub fn normalize(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
        v4 => v4,
    }
}

fn prefix_from_mask(mask: IpAddr) -> u8 {
    match mask {
        IpAddr::V4(m) => u32::from(m).count_ones() as u8,
        IpAddr::V6(m) => u128::from(m).count_ones() as u8,
    }
}

/// An interface address with its subnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfNet {
    pub interface: String,
    pub local: IpAddr,
    pub net: Cidr,
}

/// Addresses and subnets of the matching interfaces.
pub fn interface_networks(interface: &str) -> Vec<IfNet> {
    let mut out = Vec::new();
    let Ok(addrs) = nix::ifaddrs::getifaddrs() else { return out };
    for a in addrs {
        if interface != "*" && a.interface_name != interface {
            continue;
        }
        if a.interface_name == "lo" {
            continue;
        }
        let (Some(addr), Some(mask)) = (a.address, a.netmask) else { continue };
        let pair = if let (Some(a4), Some(m4)) = (addr.as_sockaddr_in(), mask.as_sockaddr_in()) {
            Some((IpAddr::V4(a4.ip()), IpAddr::V4(m4.ip())))
        } else if let (Some(a6), Some(m6)) = (addr.as_sockaddr_in6(), mask.as_sockaddr_in6()) {
            Some((IpAddr::V6(a6.ip()), IpAddr::V6(m6.ip())))
        } else {
            None
        };
        if let Some((local, mask)) = pair {
            out.push(IfNet {
                interface: a.interface_name.clone(),
                local,
                net: Cidr { addr: local, prefix: prefix_from_mask(mask) },
            });
        }
    }
    out
}

fn no_address(interface: &str, others: &[String]) -> String {
    let which =
        if interface == "*" { "no network interface".into() } else { format!("the network interface {interface}") };
    let has = if interface == "*" { "has an" } else { "has no" };
    let hint = match others {
        [] => "connect the player to the network".to_string(),
        [one] => format!("{one} has one: set interface = \"{one}\" under [network] in prmp.toml and restart prmpd"),
        l => format!(
            "these have one: {}; set interface (or \"*\" for all) under [network] in prmp.toml and restart prmpd",
            l.join(", ")
        ),
    };
    format!("no app can connect: {which} {has} address; {hint}")
}

/// Decides whether a connection is allowed. Interface data is cached briefly
/// so DHCP/SLAAC changes are picked up without a restart.
pub struct NetFilter {
    interface: String,
    extra: Vec<Cidr>,
    cache: Mutex<(Instant, Vec<IfNet>)>,
}

impl NetFilter {
    pub fn new(interface: &str, extra: &[String]) -> Self {
        NetFilter {
            interface: interface.to_string(),
            extra: extra.iter().filter_map(|s| Cidr::parse(s)).collect(),
            cache: Mutex::new((Instant::now() - Duration::from_secs(3600), vec![])),
        }
    }

    fn nets(&self) -> Vec<IfNet> {
        let mut c = self.cache.lock().unwrap();
        if c.0.elapsed() > Duration::from_secs(10) {
            *c = (Instant::now(), interface_networks(&self.interface));
        }
        c.1.clone()
    }

    /// Why no app can connect, if so: the interface has no address.
    pub fn trouble(&self) -> Option<String> {
        if !self.nets().is_empty() {
            return None;
        }
        let mut others: Vec<String> = interface_networks("*").into_iter().map(|n| n.interface).collect();
        others.sort();
        others.dedup();
        Some(no_address(&self.interface, &others))
    }

    /// `peer` = client address, `local` = our address the client connected to.
    pub fn allowed(&self, peer: IpAddr, local: IpAddr) -> bool {
        let peer = normalize(peer);
        let local = normalize(local);
        if peer.is_loopback() && local.is_loopback() {
            return true;
        }
        if self.extra.iter().any(|c| c.contains(peer)) {
            return true;
        }
        Self::check(&self.nets(), peer, local)
    }

    fn check(nets: &[IfNet], peer: IpAddr, local: IpAddr) -> bool {
        // The client must have reached us on one of the interface's own
        // addresses, and come from that address's subnet.
        let (peer, local) = (normalize(peer), normalize(local));
        nets.iter().any(|n| normalize(n.local) == local && n.net.contains(peer))
    }

    /// Our own addresses on the interface (for the pairing QR code), IPv4
    /// first, then IPv6 ULA/global, link-local last.
    pub fn local_addresses(&self) -> Vec<IpAddr> {
        let mut v: Vec<IpAddr> = self.nets().into_iter().map(|n| n.local).collect();
        v.sort_by_key(|ip| match ip {
            IpAddr::V4(_) => 0,
            IpAddr::V6(a) if (a.segments()[0] & 0xffc0) == 0xfe80 => 2,
            IpAddr::V6(_) => 1,
        });
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn says_why_no_app_can_connect() {
        let m = no_address("eth0", &["wlan0".into()]);
        assert!(m.contains("eth0 has no address; wlan0 has one: set interface = \"wlan0\""), "{m}");
        assert!(no_address("*", &[]).contains("no network interface has an address; connect"));
        assert!(NetFilter::new("none9", &[]).trouble().unwrap().contains("none9"));
    }

    #[test]
    fn cidr_matching() {
        let c = Cidr::parse("192.168.1.0/24").unwrap();
        assert!(c.contains(ip("192.168.1.77")));
        assert!(c.contains(ip("::ffff:192.168.1.77")), "IPv4-mapped");
        assert!(!c.contains(ip("192.168.2.1")));
        let c6 = Cidr::parse("fd00:1:2:3::/64").unwrap();
        assert!(c6.contains(ip("fd00:1:2:3::abcd")));
        assert!(!c6.contains(ip("fd00:1:2:4::1")));
        assert!(Cidr::parse("1.2.3.4/33").is_none());
        assert!(Cidr::parse("0.0.0.0/0").unwrap().contains(ip("8.8.8.8")));
    }

    #[test]
    fn filter_rules() {
        let nets = vec![
            IfNet { interface: "eth0".into(), local: ip("192.168.1.10"), net: Cidr::parse("192.168.1.10/24").unwrap() },
            IfNet { interface: "eth0".into(), local: ip("fe80::1"), net: Cidr::parse("fe80::1/64").unwrap() },
        ];
        assert!(NetFilter::check(&nets, ip("192.168.1.50"), ip("192.168.1.10")));
        assert!(NetFilter::check(&nets, ip("::ffff:192.168.1.50"), ip("::ffff:192.168.1.10")), "dual-stack socket");
        assert!(!NetFilter::check(&nets, ip("203.0.113.5"), ip("192.168.1.10")), "internet client");
        assert!(!NetFilter::check(&nets, ip("192.168.1.50"), ip("10.0.0.1")), "arrived on another interface");
        assert!(NetFilter::check(&nets, ip("fe80::99"), ip("fe80::1")));
        let f = NetFilter::new("none-such", &["10.8.0.0/24".into()]);
        assert!(f.allowed(ip("10.8.0.3"), ip("192.168.1.10")));
        assert!(f.allowed(ip("127.0.0.1"), ip("127.0.0.1")));
        assert!(!f.allowed(ip("192.168.1.50"), ip("192.168.1.10")));
    }
}
