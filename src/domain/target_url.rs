use std::net::{IpAddr, Ipv4Addr};

use kakarot::{Error, Result};
use url::{Host, Url};

/// The longest address a link may lead to.
const MAX_URL: usize = 4096;

const NOT_AN_ADDRESS: &str =
    "That isn\u{2019}t a web address. Check it for spaces or missing parts.";
const PRIVATE: &str = "That address is on a private network, so nobody else could open it.";

/// Whether `ip` is not on the public internet: loopback, private,
/// link-local, shared, reserved, multicast, or an IPv6 form of one.
#[must_use]
pub fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0 && (c == 0 || c == 2))
                || (a == 198 && (b == 18 || b == 19))
                || (a == 198 && b == 51 && c == 100)
                || (a == 203 && b == 0 && c == 113)
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            let embedded = |hi: u16, lo: u16| {
                let [a, b] = hi.to_be_bytes();
                let [c, d] = lo.to_be_bytes();
                is_private_ip(IpAddr::V4(Ipv4Addr::new(a, b, c, d)))
            };
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] & 0xffc0) == 0xfec0
                || (s[0] == 0x2001 && s[1] == 0x0db8)
                // NAT64 inside one network, and Teredo.
                || s[..3] == [0x64, 0xff9b, 1]
                || s[..2] == [0x2001, 0]
                // IPv4-mapped, IPv4-compatible, NAT64 and 6to4 addresses.
                || (s[..5] == [0; 5] && (s[5] == 0 || s[5] == 0xffff) && embedded(s[6], s[7]))
                || (s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] && embedded(s[6], s[7]))
                || (s[0] == 0x2002 && embedded(s[1], s[2]))
        }
    }
}

/// The host of `url` without a trailing dot, in lower case; empty when it
/// has none.
#[must_use]
pub fn url_host(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_end_matches('.').to_owned()))
        .unwrap_or_default()
}

/// Whether `s` looks like a public host name: at least two labels of
/// letters, digits and hyphens.
#[must_use]
pub fn looks_like_host(s: &str) -> bool {
    s.len() <= 253
        && s.contains('.')
        && !s
            .rsplit('.')
            .next()
            .is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()))
        && s.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// Check an address a link should lead to and return its normal form. An
/// address without a scheme gets `https://`.
///
/// # Errors
/// What is wrong with it, for `field`.
pub fn check_target(raw: &str, field: &str) -> Result<String> {
    let bad = |m: &str| Err(Error::invalid(m, [(field, m)]));
    let raw = raw.trim();
    if raw.is_empty() {
        return bad("Paste a link to shorten.");
    }
    if raw.len() > MAX_URL {
        return bad("That link is too long. The most is 4,096 characters.");
    }
    let parsed = match Url::parse(raw) {
        // "example.com:8080/x" parses as the scheme "example.com".
        Ok(u) if !u.cannot_be_a_base() || !u.scheme().contains('.') => Some(u),
        _ => Url::parse(&format!("https://{raw}")).ok(),
    };
    let Some(u) = parsed else {
        return bad(NOT_AN_ADDRESS);
    };
    if !matches!(u.scheme(), "http" | "https") {
        return bad("Only http and https links can be shortened.");
    }
    if !u.username().is_empty() || u.password().is_some() {
        return bad("Remove the user name and password from the link.");
    }
    match u.host() {
        Some(Host::Ipv4(ip)) if is_private_ip(ip.into()) => return bad(PRIVATE),
        Some(Host::Ipv6(ip)) if is_private_ip(ip.into()) => return bad(PRIVATE),
        Some(Host::Ipv4(_) | Host::Ipv6(_)) => {}
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            let private = [".localhost", ".local", ".internal", ".home.arpa", ".lan"];
            if d == "localhost" || private.iter().any(|p| d.ends_with(p)) {
                return bad(PRIVATE);
            }
            if !d.contains('.') {
                return bad(NOT_AN_ADDRESS);
            }
        }
        None => return bad(NOT_AN_ADDRESS),
    }
    Ok(u.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_addresses_are_normalised() {
        for (raw, want) in [
            ("example.com", "https://example.com/"),
            (
                " https://Example.com/a?b=c#d ",
                "https://example.com/a?b=c#d",
            ),
            ("example.com:8080/x", "https://example.com:8080/x"),
            (
                "https://bücher.example/ü",
                "https://xn--bcher-kva.example/%C3%BC",
            ),
            ("http://8.8.8.8/", "http://8.8.8.8/"),
        ] {
            assert_eq!(check_target(raw, "url").unwrap(), want, "{raw}");
        }
    }

    #[test]
    fn unsafe_addresses_are_refused() {
        for raw in [
            "",
            "not a link",
            "word",
            "javascript:alert(1)",
            "data:text/html,x",
            "ftp://example.com/",
            "http://localhost:3000",
            "http://app.localhost",
            "http://localhost./",
            "http://127.0.0.1",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://10.1.2.3",
            "http://172.16.0.1",
            "http://192.168.1.1",
            "http://169.254.169.254/latest",
            "http://100.64.0.1",
            "http://[::1]/",
            "http://[::ffff:10.0.0.1]/",
            "http://[64:ff9b::7f00:1]/",
            "http://[2002:0a00:0001::]/",
            "http://[64:ff9b:1::a00:1]/",
            "http://[2001:0:a00:1::1]/",
            "http://[fd00::1]/",
            "http://printer.local",
            "https://bank.example@evil.example/",
        ] {
            let e = check_target(raw, "url").expect_err(raw);
            assert!(e.fields.contains_key("url"));
        }
    }

    #[test]
    fn hosts() {
        for ok in ["go.example.com", "a-b.co"] {
            assert!(looks_like_host(ok), "{ok}");
        }
        for bad in [
            "localhost",
            "1.2.3.4",
            "-a.com",
            "a..com",
            "a b.com",
            "http://a.com",
            "a.com/x",
        ] {
            assert!(!looks_like_host(bad), "{bad}");
        }
    }
}
