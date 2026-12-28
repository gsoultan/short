use kakarot::middleware::Validate;
use kakarot::{Error, HttpRequest, Result, Schema};
use kinetio_http::json::{FromJson, ToJson};
use kinetio_http::protobuf::Message;

/// Characters in a random code: 62^7 is about 3.5 trillion.
pub const CODE_LEN: usize = 7;
/// The most targets a link may have besides its main address.
pub const MAX_TARGETS: usize = 20;
/// The most links one import call takes.
pub const MAX_IMPORT: usize = 200;
/// The devices a rule can name.
pub const DEVICES: [&str; 3] = ["phone", "tablet", "computer"];

/// First path segments short itself serves, which no link may take.
/// (`index` is the app's page to its service worker.)
const RESERVED: [&str; 12] = [
    "app", "api", "assets", "healthz", "static", "admin", "login", "robots", "favicon", "metrics",
    "index", "setup",
];

/// Another address a link can lead to. With a `country` or `device` it is
/// a rule: matching visitors go there. With neither it is a side of an A/B
/// split, chosen by `weight`.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Target {
    /// Its id; leave it out for a new one. Keeping the id keeps its click
    /// counts.
    #[proto(1)]
    pub id: Option<i64>,
    /// Where it leads.
    #[proto(2)]
    pub url: String,
    /// An ISO 3166 country code such as `ID`; left out for any.
    #[proto(3)]
    pub country: Option<String>,
    /// `phone`, `tablet` or `computer`; left out for any.
    #[proto(4)]
    pub device: Option<String>,
    /// Its share of an A/B split, against the other weights; 1 if left
    /// out.
    #[proto(5)]
    pub weight: Option<i32>,
}

impl Target {
    /// The country it is for; empty for any.
    #[must_use]
    pub fn country(&self) -> &str {
        self.country.as_deref().unwrap_or_default()
    }

    /// The device it is for; empty for any.
    #[must_use]
    pub fn device(&self) -> &str {
        self.device.as_deref().unwrap_or_default()
    }

    /// Whether it is a country or device rule, not a side of a split.
    #[must_use]
    pub fn is_rule(&self) -> bool {
        !self.country().is_empty() || !self.device().is_empty()
    }

    /// Whether this rule is for a visitor from `country` on `device`.
    #[must_use]
    pub fn matches(&self, country: &str, device: &str) -> bool {
        self.is_rule()
            && (self.country().is_empty() || self.country() == country)
            && (self.device().is_empty() || self.device() == device)
    }
}

/// A list of targets, so an update can tell "none" from "unchanged".
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct TargetList {
    /// The targets, in order; the first rule that matches wins.
    #[proto(1)]
    pub items: Vec<Target>,
}

/// A short link.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Link {
    /// Its id.
    #[proto(1)]
    pub id: i64,
    /// The part after the slash.
    #[proto(2)]
    pub code: String,
    /// The domain it is on.
    #[proto(3)]
    pub host: String,
    /// The whole short address.
    #[proto(4)]
    pub short_url: String,
    /// Where it leads.
    #[proto(5)]
    pub url: String,
    /// `active`, `expired` or `blocked`.
    #[proto(6)]
    pub status: String,
    /// Every click so far.
    #[proto(7)]
    pub clicks: i64,
    /// When it stops working (Unix seconds), or 0 for never.
    #[proto(8)]
    pub expires_at: i64,
    /// Whether it asks for a password.
    #[proto(9)]
    pub has_password: bool,
    /// When it was made (Unix seconds).
    #[proto(10)]
    pub created_at: i64,
    /// The main address's share of an A/B split.
    #[proto(11)]
    pub weight: i32,
    /// Country and device rules, and the other sides of an A/B split.
    #[proto(12)]
    pub targets: Vec<Target>,
    /// Clicks on each of the last 14 days (UTC), oldest first; only in
    /// lists.
    #[proto(13)]
    pub recent: Vec<i64>,
}

/// Makes a short link.
#[derive(Clone, Default, PartialEq, HttpRequest, FromJson, Schema, Message)]
pub struct ShortenLink {
    /// The long address.
    #[proto(1)]
    pub url: String,
    /// A custom ending; left out for a random one.
    #[proto(2)]
    pub alias: Option<String>,
    /// One of your verified domains; left out for the main one.
    #[proto(3)]
    pub host: Option<String>,
    /// When it stops working (Unix seconds); left out for never.
    #[proto(4)]
    pub expires_at: Option<i64>,
    /// A password visitors must enter.
    #[proto(5)]
    pub password: Option<String>,
    /// The main address's share of an A/B split; 1 if left out.
    #[proto(6)]
    pub weight: Option<i32>,
    /// Country and device rules, and the other sides of an A/B split.
    #[proto(7)]
    pub targets: Option<TargetList>,
    /// Your own id for this request, at most 64 characters. Sending it
    /// again returns the link it made before, so a request without an
    /// answer can be repeated.
    #[proto(8)]
    pub request_id: Option<String>,
}

/// Changes a link. A field left out stays as it is.
#[derive(Clone, Default, PartialEq, HttpRequest, Message)]
pub struct UpdateLink {
    /// Which.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
    /// The new address.
    #[proto(2)]
    pub url: Option<String>,
    /// The new end (Unix seconds); 0 removes it.
    #[proto(3)]
    pub expires_at: Option<i64>,
    /// The new password; empty removes it.
    #[proto(4)]
    pub password: Option<String>,
    /// The main address's new share of an A/B split.
    #[proto(5)]
    pub weight: Option<i32>,
    /// The new targets, replacing all of them.
    #[proto(6)]
    pub targets: Option<TargetList>,
}

impl std::fmt::Debug for ShortenLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShortenLink")
            .field("url", &self.url)
            .field("alias", &self.alias)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for UpdateLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateLink")
            .field("id", &self.id)
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// Check a custom ending.
///
/// # Errors
/// What is wrong with it, for the `alias` field.
pub fn check_alias(alias: &str) -> Result<()> {
    let problem = if !(3..=32).contains(&alias.len())
        || !alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        "Use 3 to 32 letters, numbers or hyphens."
    } else if is_reserved(alias) {
        "That ending is used by the app itself. Try another name."
    } else {
        return Ok(());
    };
    Err(Error::invalid(problem, [("alias", problem)]))
}

/// Whether short serves something of its own at `/{code}`.
#[must_use]
pub fn is_reserved(code: &str) -> bool {
    RESERVED.iter().any(|r| r.eq_ignore_ascii_case(code))
}

/// A random code that is not reserved.
#[must_use]
pub fn random_code() -> String {
    loop {
        let code = super::random_base62(CODE_LEN);
        if !is_reserved(&code) {
            return code;
        }
    }
}

/// The checks on targets that need no database: how many, which devices,
/// countries and weights, and that every rule can match someone.
///
/// # Errors
/// What is wrong, for the `targets` field.
pub fn check_targets(targets: &[Target]) -> Result<()> {
    let bad = |m: &str| Err(Error::invalid(m, [("targets", m)]));
    if targets.len() > MAX_TARGETS {
        return bad("A link can have at most 20 other addresses.");
    }
    for (i, t) in targets.iter().enumerate() {
        if !t.device().is_empty() && !DEVICES.contains(&t.device()) {
            return bad("Choose phone, tablet or computer.");
        }
        let country = t.country().as_bytes();
        if !country.is_empty()
            && !(country.len() == 2 && country.iter().all(u8::is_ascii_uppercase))
        {
            return bad("Use a two-letter country code, like ID.");
        }
        check_weight(t.weight, "targets")?;
        let covered = |above: &Target| {
            above.is_rule()
                && (above.country().is_empty() || above.country() == t.country())
                && (above.device().is_empty() || above.device() == t.device())
        };
        if t.is_rule() && targets.iter().take(i).any(covered) {
            return bad("A rule above already covers these people, so this one is never used.");
        }
    }
    Ok(())
}

/// Check a share of an A/B split.
///
/// # Errors
/// What is wrong, for `field`.
pub fn check_weight(weight: Option<i32>, field: &str) -> Result<()> {
    if weight.is_none_or(|w| (1..=1000).contains(&w)) {
        return Ok(());
    }
    let m = "Use a weight between 1 and 1,000.";
    Err(Error::invalid(m, [(field, m)]))
}

/// Reads one link.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct GetLink {
    /// Which.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
}

/// Deletes a link. It can be restored for a day.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct DeleteLink {
    /// Which.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
}

/// Brings back a link deleted less than a day ago.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct RestoreLink {
    /// Which.
    #[proto(1)]
    pub id: i64,
}

/// Lists the caller's links.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct ListLinks {
    /// Only links whose code or address contains this.
    #[proto(1)]
    #[http(query = "query")]
    pub query: String,
    /// `active`, `expired`, `blocked`, or empty for all.
    #[proto(2)]
    #[http(query = "status")]
    pub status: String,
    /// `newest` (the default) or `clicks`.
    #[proto(3)]
    #[http(query = "sort")]
    pub sort: String,
    /// The `next` of the page before.
    #[proto(4)]
    #[http(query = "cursor")]
    pub cursor: String,
    /// How many, up to 200; 0 for 50.
    #[proto(5)]
    #[http(query = "limit")]
    pub limit: i32,
}

impl Validate for ListLinks {
    fn validate(&self) -> Result<()> {
        let mut fields = Vec::new();
        if !["", "active", "expired", "blocked"].contains(&self.status.as_str()) {
            fields.push(("status", "must be active, expired or blocked"));
        }
        if !["", "newest", "clicks"].contains(&self.sort.as_str()) {
            fields.push(("sort", "must be newest or clicks"));
        }
        if !(0..=200).contains(&self.limit) {
            fields.push(("limit", "must be 1 to 200"));
        }
        if fields.is_empty() {
            Ok(())
        } else {
            Err(Error::invalid("invalid list request", fields))
        }
    }
}

/// A page of links.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct LinkPage {
    /// The links.
    #[proto(1)]
    pub links: Vec<Link>,
    /// The cursor of the next page; empty on the last.
    #[proto(2)]
    pub next: String,
}

/// Makes many links at once.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct ImportLinks {
    /// The links, at most 200.
    #[proto(1)]
    pub links: Vec<ShortenLink>,
}

impl Validate for ImportLinks {
    fn validate(&self) -> Result<()> {
        if self.links.len() <= MAX_IMPORT {
            return Ok(());
        }
        Err(Error::invalid(
            "Import at most 200 links at a time.",
            [("links", "at most 200")],
        ))
    }
}

/// What became of one imported row.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct ImportedRow {
    /// The short address, when it worked.
    #[proto(1)]
    pub short_url: String,
    /// What was wrong, when it did not.
    #[proto(2)]
    pub error: String,
}

/// The answer to an import: one row for each link sent, in order.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Imported {
    /// The rows.
    #[proto(1)]
    pub rows: Vec<ImportedRow>,
}

/// Draws the QR code of a short address.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct GetQrCode {
    /// The code of the link.
    #[proto(1)]
    #[http(query = "code")]
    pub code: String,
    /// Its domain; empty for the main one.
    #[proto(2)]
    #[http(query = "host")]
    pub host: String,
}

/// A QR code.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct QrCode {
    /// The drawing, as an SVG document.
    #[proto(1)]
    pub svg: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases() {
        for ok in ["launch", "a-b", "Q12026"] {
            assert!(check_alias(ok).is_ok(), "{ok}");
        }
        for bad in [
            "ab",
            "with space",
            "a/b",
            "app",
            "API",
            "emoji✓",
            &"x".repeat(33),
        ] {
            assert!(check_alias(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn codes_are_base62_and_differ() {
        let (a, b) = (random_code(), random_code());
        assert_eq!(a.len(), CODE_LEN);
        assert!(a.bytes().all(|b| b.is_ascii_alphanumeric()));
        assert_ne!(a, b);
    }

    #[test]
    fn targets_are_checked() {
        let t = |country: &str, device: &str, weight| Target {
            country: Some(country.into()),
            device: Some(device.into()),
            weight: Some(weight),
            ..Target::default()
        };
        assert!(
            check_targets(&[
                t("ID", "phone", 1),
                t("ID", "", 1),
                t("", "", 50),
                t("", "", 1)
            ])
            .is_ok()
        );
        assert!(check_targets(&[t("id", "", 1)]).is_err());
        assert!(check_targets(&[t("", "watch", 1)]).is_err());
        assert!(check_targets(&[t("", "", 0)]).is_err());
        assert!(check_targets(&[t("ID", "", 1), t("ID", "phone", 1)]).is_err());
        assert!(check_targets(&vec![Target::default(); MAX_TARGETS + 1]).is_err());
    }
}
