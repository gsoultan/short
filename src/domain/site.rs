use kinetio_http::protobuf::Message;

/// Where this server is reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    /// The main short domain, such as `sho.rt` (with a port in
    /// development).
    pub host: String,
    /// Whether it is served over HTTPS.
    pub https: bool,
    /// Whether visitors without an account may shorten links.
    pub allow_anonymous: bool,
    /// Whether anyone may make an account.
    pub allow_sign_up: bool,
}

impl Site {
    /// The whole short address of `code` on `host`.
    #[must_use]
    pub fn short_url(&self, host: &str, code: &str) -> String {
        let scheme = if self.https { "https" } else { "http" };
        format!("{scheme}://{host}/{code}")
    }
}

/// Reads what the app needs to know before anyone signs in.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct GetSite {}

/// What the app needs to know before anyone signs in.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct SiteInfo {
    /// The main short domain.
    #[proto(1)]
    pub host: String,
    /// Whether visitors without an account may shorten links.
    #[proto(2)]
    pub allow_anonymous: bool,
    /// Whether this server can tell a visitor's country.
    #[proto(3)]
    pub knows_countries: bool,
    /// Whether anyone may make an account.
    #[proto(4)]
    pub allow_sign_up: bool,
}

/// A custom domain.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Domain {
    /// Its id.
    #[proto(1)]
    pub id: i64,
    /// The host name.
    #[proto(2)]
    pub host: String,
    /// Whether its DNS record was found.
    #[proto(3)]
    pub verified: bool,
    /// The name of the TXT record that proves it is yours.
    #[proto(4)]
    pub record_name: String,
    /// The value of that record.
    #[proto(5)]
    pub record_value: String,
    /// How many links use it.
    #[proto(6)]
    pub links: i64,
    /// When its DNS was last looked at; 0 for never.
    #[proto(7)]
    pub checked_at: i64,
    /// Why the last look did not verify it.
    #[proto(8)]
    pub problem: String,
}

/// Lists the account's domains.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ListDomains {}

/// The account's domains, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Domains {
    /// The domains.
    #[proto(1)]
    pub domains: Vec<Domain>,
}

/// Adds a domain, to be checked next.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct AddDomain {
    /// The host name.
    #[proto(1)]
    pub host: String,
}

/// Looks for a domain's DNS record.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct CheckDomain {
    /// Which.
    #[proto(1)]
    pub id: i64,
}

/// Removes a domain no link uses.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct RemoveDomain {
    /// Which.
    #[proto(1)]
    pub id: i64,
}
