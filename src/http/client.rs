//! Whose request it is, when proxies stand between the visitor and this
//! server.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};

use kinetio_http::Request;

/// A range of addresses, such as `10.0.0.0/8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Network {
    start: IpAddr,
    bits: u8,
}

impl Network {
    /// Read an address, or an address and a length. A network of every
    /// address is refused: then nothing in `X-Forwarded-For` could be
    /// told from what the visitor wrote there.
    #[must_use]
    pub fn parse(text: &str) -> Option<Network> {
        let (ip, bits) = match text.split_once('/') {
            Some((ip, bits)) => (ip, Some(bits.parse::<u8>().ok()?)),
            None => (text, None),
        };
        let start: IpAddr = ip.parse().ok()?;
        let most = if start.is_ipv4() { 32 } else { 128 };
        let bits = bits.unwrap_or(most);
        (1..=most)
            .contains(&bits)
            .then_some(Network { start, bits })
    }

    fn contains(&self, ip: IpAddr) -> bool {
        let bits = u32::from(self.bits);
        match (self.start, ip) {
            (IpAddr::V4(a), IpAddr::V4(b)) => (a.to_bits() ^ b.to_bits()).leading_zeros() >= bits,
            (IpAddr::V6(a), IpAddr::V6(b)) => (a.to_bits() ^ b.to_bits()).leading_zeros() >= bits,
            _ => false,
        }
    }
}

/// The addresses Cloudflare connects from, as listed on
/// <https://www.cloudflare.com/ips/>. The list last changed in 2023.
const CLOUDFLARE: [&str; 22] = [
    "103.21.244.0/22",
    "103.22.200.0/22",
    "103.31.4.0/22",
    "104.16.0.0/13",
    "104.24.0.0/14",
    "108.162.192.0/18",
    "131.0.72.0/22",
    "141.101.64.0/18",
    "162.158.0.0/15",
    "172.64.0.0/13",
    "173.245.48.0/20",
    "188.114.96.0/20",
    "190.93.240.0/20",
    "197.234.240.0/22",
    "198.41.128.0/17",
    "2400:cb00::/32",
    "2606:4700::/32",
    "2803:f800::/32",
    "2405:b500::/32",
    "2405:8100::/32",
    "2a06:98c0::/29",
    "2c0f:f248::/32",
];

/// Which proxies are believed about the visitor's address
/// (`TRUST_PROXY`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Trust {
    /// None: whoever connects is the visitor.
    #[default]
    Nobody,
    /// Whoever connects is one proxy.
    Peer,
    /// The proxies at these addresses, and no others.
    Listed {
        /// Proxies that add to `X-Forwarded-For`.
        proxies: Vec<Network>,
        /// Cloudflare's, which name the visitor in `CF-Connecting-IP`.
        cloudflare: Vec<Network>,
    },
}

impl Trust {
    /// Read `1`, `0`, or a list of addresses, networks and `cloudflare`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Trust> {
        match text {
            "0" | "false" | "no" => return Some(Trust::Nobody),
            "1" | "true" | "yes" => return Some(Trust::Peer),
            _ => {}
        }
        let (mut proxies, mut cloudflare) = (Vec::new(), Vec::new());
        for item in text.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if item.eq_ignore_ascii_case("cloudflare") {
                cloudflare = CLOUDFLARE.into_iter().filter_map(Network::parse).collect();
            } else {
                proxies.push(Network::parse(item)?);
            }
        }
        (!proxies.is_empty() || !cloudflare.is_empty()).then_some(Trust::Listed {
            proxies,
            cloudflare,
        })
    }

    /// The visitor's address, for a connection from `peer`. `hops` is
    /// `X-Forwarded-For` from its end, where each proxy adds the address
    /// it saw; `None` is an entry that is no address. Anything before
    /// the first address that is not a proxy's came from the visitor, who
    /// may lie.
    fn visitor(
        &self,
        peer: IpAddr,
        mut hops: impl Iterator<Item = Option<IpAddr>>,
        cloudflare_says: impl FnOnce() -> Option<IpAddr>,
    ) -> IpAddr {
        let within = |all: &[Network], ip| all.iter().any(|n| n.contains(ip));
        match self {
            Trust::Nobody => peer,
            Trust::Peer => hops.next().flatten().unwrap_or(peer),
            Trust::Listed {
                proxies,
                cloudflare,
            } => {
                let mut ip = peer;
                loop {
                    // Not the next hop: a Cloudflare Worker also has such
                    // an address, and writes what it likes before it.
                    if within(cloudflare, ip) {
                        return cloudflare_says().unwrap_or(ip);
                    }
                    if !within(proxies, ip) {
                        return ip;
                    }
                    match hops.next().flatten() {
                        Some(next) => ip = next,
                        None => return ip,
                    }
                }
            }
        }
    }

    fn believes(&self, peer: IpAddr) -> bool {
        match self {
            Trust::Nobody => false,
            Trust::Peer => true,
            Trust::Listed {
                proxies,
                cloudflare,
            } => proxies.iter().chain(cloudflare).any(|n| n.contains(peer)),
        }
    }
}

/// An address as proxies write it: some add the port.
fn address(text: &str) -> Option<IpAddr> {
    let text = text.trim();
    let bare = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(text);
    bare.parse()
        .ok()
        .or_else(|| text.parse::<SocketAddr>().ok().map(|a| a.ip()))
        .map(|ip: IpAddr| ip.to_canonical())
}

/// Say once that a proxy may be in front and is not believed. Its
/// visitors then share one address, and so one limit on passwords.
fn warn(peer: IpAddr) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        eprintln!(
            "short: a request from {peer} has X-Forwarded-For, which TRUST_PROXY does not allow. \
             If that is your proxy, all its visitors now count as one; see TRUST_PROXY in the README."
        );
    }
}

/// The visitor's address.
#[must_use]
pub fn client_ip(req: &Request<'_>, trust: &Trust) -> IpAddr {
    let peer = req
        .peer()
        .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |p| p.ip())
        .to_canonical();
    if !trust.believes(peer) {
        if req.header("x-forwarded-for").is_some() {
            warn(peer);
        }
        return peer;
    }
    // Several headers are one list, in order.
    let lists: Vec<&[u8]> = req
        .headers()
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case("x-forwarded-for"))
        .map(|h| h.value)
        .collect();
    let hops = lists
        .iter()
        .rev()
        .flat_map(|list| list.rsplit(|b| *b == b','))
        .map(|hop| std::str::from_utf8(hop).ok().and_then(address));
    trust.visitor(peer, hops, || {
        req.header("cf-connecting-ip").and_then(address)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visitor(trust: &str, peer: &str, forwarded: &str, cloudflare: &str) -> String {
        let hops = forwarded.rsplit(',').filter(|h| !h.is_empty()).map(address);
        Trust::parse(trust)
            .unwrap()
            .visitor(peer.parse().unwrap(), hops, || address(cloudflare))
            .to_string()
    }

    #[test]
    fn one_proxy() {
        let lie = "1.1.1.1, 203.0.113.9";
        assert_eq!(visitor("0", "10.0.0.2", lie, "8.8.8.8"), "10.0.0.2");
        assert_eq!(visitor("1", "10.0.0.2", lie, "8.8.8.8"), "203.0.113.9");
        assert_eq!(visitor("1", "10.0.0.2", "", ""), "10.0.0.2");
        assert_eq!(visitor("1", "10.0.0.2", "unknown", ""), "10.0.0.2");
        assert_eq!(visitor("10.0.0.2", "10.0.0.2", lie, ""), "203.0.113.9");
        assert_eq!(
            visitor("10.0.0.2", "10.0.0.3", lie, "8.8.8.8"),
            "10.0.0.3",
            "not a proxy, so not believed"
        );
    }

    #[test]
    fn proxies_behind_proxies() {
        let trust = "127.0.0.1, 10.1.0.0/16";
        let hops = "1.1.1.1, 203.0.113.9, 10.1.2.3";
        assert_eq!(visitor(trust, "127.0.0.1", hops, ""), "203.0.113.9");
        assert_eq!(
            visitor(trust, "127.0.0.1", "1.1.1.1, 10.2.0.1", ""),
            "10.2.0.1"
        );
        assert_eq!(
            visitor(trust, "127.0.0.1", "10.1.0.9, 10.1.0.8", ""),
            "10.1.0.9",
            "a proxy itself"
        );
    }

    #[test]
    fn cloudflare_names_the_visitor() {
        let trust = "127.0.0.1,cloudflare";
        let edge = "172.70.1.2";
        // Straight to this server, and through a proxy that adds to what
        // Cloudflare sent or replaces it.
        assert_eq!(
            visitor("cloudflare", edge, "203.0.113.9", "203.0.113.9"),
            "203.0.113.9"
        );
        for hops in ["203.0.113.9, 172.70.1.2", "172.70.1.2"] {
            assert_eq!(
                visitor(trust, "127.0.0.1", hops, "203.0.113.9"),
                "203.0.113.9"
            );
        }
        // Someone who goes around Cloudflare cannot use its header.
        assert_eq!(
            visitor(trust, "127.0.0.1", "198.51.100.7", "203.0.113.9"),
            "198.51.100.7"
        );
        // A Worker's address is Cloudflare's too; what it wrote before
        // that is not believed.
        let worker = "2a06:98c0:3600::103";
        assert_eq!(
            visitor(trust, "127.0.0.1", &format!("1.1.1.1, {worker}"), worker),
            worker
        );
        assert_eq!(visitor(trust, "127.0.0.1", edge, ""), edge);
    }

    #[test]
    fn addresses_as_proxies_write_them() {
        for (text, want) in [
            (" 203.0.113.9 ", "203.0.113.9"),
            ("203.0.113.9:4711", "203.0.113.9"),
            ("2001:db8::1", "2001:db8::1"),
            ("[2001:db8::1]", "2001:db8::1"),
            ("[2001:db8::1]:4711", "2001:db8::1"),
            ("::ffff:203.0.113.9", "203.0.113.9"),
        ] {
            assert_eq!(address(text), Some(want.parse().unwrap()), "{text}");
        }
        assert_eq!(address("unknown"), None);
    }

    #[test]
    fn lists() {
        let has = |net: &str, ip: &str| Network::parse(net).unwrap().contains(ip.parse().unwrap());
        assert!(has("10.0.0.0/8", "10.255.0.1") && !has("10.0.0.0/8", "11.0.0.1"));
        assert!(
            has("2001:db8::/33", "2001:db8:7fff::") && !has("2001:db8::/33", "2001:db8:8000::")
        );
        assert!(!has("::/1", "10.0.0.1"));
        for bad in [
            "maybe",
            "2",
            ",",
            "10.0.0.0/33",
            "0.0.0.0/0",
            "::/0",
            "10.0.0.1,proxy",
            "1,cloudflare",
        ] {
            assert_eq!(Trust::parse(bad), None, "{bad}");
        }
        assert!(CLOUDFLARE.iter().all(|n| Network::parse(n).is_some()));
    }
}
