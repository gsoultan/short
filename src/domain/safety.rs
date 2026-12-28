use kakarot::middleware::Validate;
use kakarot::{Error, Result};
use kinetio_http::protobuf::Message;

use super::{Link, looks_like_host};

/// Services that shorten links. A link to one hides where it leads, from
/// visitors and from the blocklists.
const SHORTENERS: [&str; 44] = [
    "1url.com",
    "adf.ly",
    "bit.do",
    "bit.ly",
    "bitly.com",
    "bl.ink",
    "buff.ly",
    "clck.ru",
    "cutt.ly",
    "da.gd",
    "dub.sh",
    "goo.gl",
    "goo.su",
    "is.gd",
    "j.mp",
    "kutt.it",
    "n9.cl",
    "ouo.io",
    "ow.ly",
    "qrco.de",
    "rb.gy",
    "rebrand.ly",
    "s.id",
    "shorte.st",
    "short.gy",
    "shorturl.asia",
    "shorturl.at",
    "smarturl.it",
    "soo.gd",
    "surl.li",
    "t.co",
    "t.ly",
    "t2m.io",
    "tiny.cc",
    "tiny.one",
    "tinyurl.com",
    "tny.im",
    "trib.al",
    "u.to",
    "urlz.fr",
    "v.gd",
    "x.gd",
    "xurl.es",
    "zpr.io",
];

/// Whether `host` is a service that shortens links. Names below one can
/// be something else: `maps.app.goo.gl` is Google Maps.
#[must_use]
pub fn is_shortener(host: &str) -> bool {
    SHORTENERS.contains(&host.strip_prefix("www.").unwrap_or(host))
}

/// Something addresses are checked against.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Checker {
    /// What it is.
    #[proto(1)]
    pub name: String,
    /// Where a list on the web comes from.
    #[proto(2)]
    pub url: String,
    /// How many sites and pages a list has.
    #[proto(3)]
    pub entries: i64,
    /// When a list on the web was last read (Unix seconds); 0 for never.
    #[proto(4)]
    pub checked_at: i64,
    /// Whether the last try to read it failed.
    #[proto(5)]
    pub failing: bool,
}

/// The admin's rule for a site and every name below it.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct SiteRule {
    /// The host name.
    #[proto(1)]
    pub host: String,
    /// Whether links may lead there whatever the blocklists say, or not
    /// at all.
    #[proto(2)]
    pub allowed: bool,
}

/// An account that may not use the server.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Suspended {
    /// Its id.
    #[proto(1)]
    pub id: i64,
    /// Its email address.
    #[proto(2)]
    pub email: String,
    /// How many links it has, all blocked.
    #[proto(3)]
    pub links: i64,
}

/// A link for the admin to judge.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ReviewedLink {
    /// The link.
    #[proto(1)]
    pub link: Option<Link>,
    /// Who made it; 0 for a visitor without an account.
    #[proto(2)]
    pub owner_id: i64,
    /// Their email address.
    #[proto(3)]
    pub owner: String,
    /// Whether they are an admin, who cannot be suspended.
    #[proto(4)]
    pub owner_is_admin: bool,
    /// How many visitors reported it.
    #[proto(5)]
    pub reports: i64,
    /// When the last one did (Unix seconds).
    #[proto(6)]
    pub reported_at: i64,
    /// Whether the admin blocked it, not a blocklist.
    #[proto(7)]
    pub by_admin: bool,
}

/// Reads what keeps the server's links safe. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct GetSafety {}

/// What keeps the server's links safe.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct SafetyInfo {
    /// Links that were reported, the most reported first, then those the
    /// admin blocked; at most 200.
    #[proto(1)]
    pub links: Vec<ReviewedLink>,
    /// The admin's rules, by name.
    #[proto(2)]
    pub sites: Vec<SiteRule>,
    /// Suspended accounts, the last one first.
    #[proto(3)]
    pub suspended: Vec<Suspended>,
    /// What addresses are checked against.
    #[proto(4)]
    pub checkers: Vec<Checker>,
}

/// Finds any link of the server. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct FindLink {
    /// Its short address.
    #[proto(1)]
    pub short_url: String,
}

/// Blocks a link or lets it go, and drops its reports. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ReviewLink {
    /// Which.
    #[proto(1)]
    pub id: i64,
    /// Whether to block it.
    #[proto(2)]
    pub block: bool,
}

/// Suspends an account, which blocks all its links, or lets it back.
/// Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct SuspendAccount {
    /// Whose.
    #[proto(1)]
    pub user_id: i64,
    /// Whether to suspend it.
    #[proto(2)]
    pub suspend: bool,
}

/// Sets the rule for a site. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct SetSite {
    /// The host name, or an address there.
    #[proto(1)]
    pub host: String,
    /// `block`, `allow`, or empty for no rule.
    #[proto(2)]
    pub rule: String,
}

impl SetSite {
    /// The host name alone, in the form addresses have it.
    #[must_use]
    pub fn site(&self) -> Option<String> {
        let typed = self.host.trim();
        let typed = typed.split_once("://").map_or(typed, |(_, rest)| rest);
        let url = url::Url::parse(&format!("https://{typed}")).ok()?;
        let host = url.host_str()?.trim_end_matches('.').to_owned();
        let is_ip = url
            .host()
            .is_some_and(|h| !matches!(h, url::Host::Domain(_)));
        (is_ip || looks_like_host(&host)).then_some(host)
    }
}

impl Validate for SetSite {
    fn validate(&self) -> Result<()> {
        if self.site().is_none() {
            let m = "Enter a site, like example.com.";
            return Err(Error::invalid(m, [("host", m)]));
        }
        if !["", "block", "allow"].contains(&self.rule.as_str()) {
            let m = "must be block, allow or empty";
            return Err(Error::invalid("invalid rule", [("rule", m)]));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorteners() {
        assert!(is_shortener("bit.ly") && is_shortener("www.tinyurl.com"));
        assert!(!is_shortener("maps.app.goo.gl") && !is_shortener("habit.ly"));
    }

    #[test]
    fn sites_are_read_from_what_was_typed() {
        for (typed, want) in [
            (" Bad.Example ", Some("bad.example")),
            ("https://bad.example/login?x", Some("bad.example")),
            ("bücher.example", Some("xn--bcher-kva.example")),
            ("203.0.114.9:8080", Some("203.0.114.9")),
            ("com", None),
            ("", None),
            ("two words.example", None),
        ] {
            let s = SetSite {
                host: typed.into(),
                ..SetSite::default()
            };
            assert_eq!(s.site().as_deref(), want, "{typed}");
        }
    }
}
