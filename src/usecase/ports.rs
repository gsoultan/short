//! What the rules need from the outside. Everything here blocks, so it
//! runs on a blocking thread; see the service.

use kakarot::Result;

use super::Rules;
use crate::domain::{
    Account, ApiKey, Checker, Delivery, Domain, Metrics, Overview, Role, SiteRule, Stats,
    Suspended, Target, User, UserInfo, VersionInfo, Webhook,
};

/// A stored link.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkRow {
    /// Its id.
    pub id: i64,
    /// The domain it is on.
    pub domain_id: i64,
    /// That domain's host.
    pub host: String,
    /// The part after the slash.
    pub code: String,
    /// Where it leads.
    pub url: String,
    /// The main address's share of a split.
    pub weight: i32,
    /// Who made it.
    pub owner: Option<i64>,
    /// How long its owner keeps click history, in days.
    pub retention_days: i32,
    /// Every click so far.
    pub clicks: i64,
    /// When it stops working.
    pub expires_at: Option<i64>,
    /// The hash of its password.
    pub password_hash: Option<String>,
    /// Whether a blocklist has one of its addresses.
    pub is_blocked: bool,
    /// Whether the admin blocked it or suspended its owner. Its owner and
    /// the blocklists cannot change that.
    pub is_removed: bool,
    /// When it was made.
    pub created_at: i64,
    /// Its rules and other sides, in order.
    pub targets: Vec<Target>,
    /// The id its owner's app gave the request that made it. Only for a
    /// new link.
    pub request_id: Option<String>,
}

impl LinkRow {
    /// Every address it can lead to.
    pub fn urls(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.url.as_str()).chain(self.targets.iter().map(|t| t.url.as_str()))
    }

    /// Whether it stopped working by `now`.
    #[must_use]
    pub fn is_expired(&self, now: i64) -> bool {
        self.expires_at.is_some_and(|at| at <= now)
    }
}

/// Which links to list.
#[derive(Clone, Debug, Default)]
pub struct LinkFilter {
    /// Text the code or address contains.
    pub query: String,
    /// `active`, `expired`, `blocked` or empty.
    pub status: String,
    /// Most clicked first, not newest first.
    pub by_clicks: bool,
    /// The clicks and id of the last link seen.
    pub after: Option<(i64, i64)>,
    /// How many.
    pub limit: i64,
    /// The time expiry is judged by.
    pub now: i64,
}

/// Links in the database. What `user` has is what they made, and for one of
/// the team what anyone in it made.
pub trait Links {
    /// Store a link and its targets; `None` when its code is taken. A
    /// request that made one before gets that one.
    fn insert_link(&self, user: &User, link: &LinkRow) -> Result<Option<LinkRow>>;
    /// A link `user` has.
    fn link(&self, user: &User, id: i64) -> Result<Option<LinkRow>>;
    /// The link at `code` on a domain, whoever owns it.
    fn link_at(&self, domain_id: i64, code: &str) -> Result<Option<LinkRow>>;
    /// Write back a changed link.
    fn update_link(&self, link: &LinkRow) -> Result<LinkRow>;
    /// Mark a link deleted, or not; returns its domain and code.
    fn set_deleted(&self, user: &User, id: i64, at: Option<i64>) -> Result<Option<(i64, String)>>;
    /// A page of links.
    fn list_links(&self, user: &User, filter: &LinkFilter) -> Result<Vec<LinkRow>>;
    /// How many links `user` has and how many are blocked, with the most
    /// clicked one.
    fn overview(&self, user: &User) -> Result<(Overview, Option<LinkRow>)>;
    /// Links after `id`, for scanning them all. Deleted ones too, since
    /// they can be brought back.
    fn links_after(&self, id: i64, limit: i64) -> Result<Vec<LinkRow>>;
    /// Block or unblock a link.
    fn set_blocked(&self, id: i64, blocked: bool) -> Result<()>;
}

/// A stored account.
#[derive(Clone, Debug, Default)]
pub struct AccountRow {
    /// Who.
    pub user: User,
    /// The hash of the password.
    pub password_hash: String,
    /// Its settings.
    pub account: Account,
    /// Whether the admin suspended it.
    pub is_suspended: bool,
}

/// Accounts, sessions and API keys in the database. Tokens and keys are
/// passed and stored as SHA-256 hashes.
pub trait Accounts {
    /// Store an account; `None` when the address is taken.
    fn insert_account(&self, email: &str, password_hash: &str, now: i64) -> Result<Option<User>>;
    /// Whether there is any account.
    fn has_accounts(&self) -> Result<bool>;
    /// Store the first account, an admin, with who else may use the
    /// server; `None` when there is an account already.
    fn insert_admin(
        &self,
        email: &str,
        password_hash: &str,
        retention_days: i32,
        rules: Rules,
        now: i64,
    ) -> Result<Option<User>>;
    /// Who may use the server; `None` when that was never set.
    fn rules(&self) -> Result<Option<Rules>>;
    /// Change who may use the server.
    fn set_rules(&self, rules: Rules) -> Result<()>;
    /// Whether new releases are installed without asking.
    fn auto_update(&self) -> Result<bool>;
    /// Change that.
    fn set_auto_update(&self, on: bool) -> Result<()>;
    /// The account with an address.
    fn account_by_email(&self, email: &str) -> Result<Option<AccountRow>>;
    /// The settings of an account.
    fn account(&self, user: i64) -> Result<Option<Account>>;
    /// Change the password, and end every session but `keep`.
    fn set_password(&self, user: i64, password_hash: &str, keep: Option<&[u8; 32]>) -> Result<()>;
    /// Change how long clicks are kept.
    fn set_retention(&self, user: i64, days: i32) -> Result<()>;
    /// Start a session.
    fn insert_session(&self, token: &[u8; 32], user: i64, expires_at: i64) -> Result<()>;
    /// Whose session it is, and when it ends.
    fn session(&self, token: &[u8; 32], now: i64) -> Result<Option<(User, i64)>>;
    /// Move a session's end.
    fn extend_session(&self, token: &[u8; 32], expires_at: i64) -> Result<()>;
    /// End a session.
    fn delete_session(&self, token: &[u8; 32]) -> Result<()>;
    /// Store an API key.
    fn insert_key(&self, user: i64, key: &ApiKey, hash: &[u8; 32]) -> Result<ApiKey>;
    /// An account's working keys, newest first.
    fn keys(&self, user: i64) -> Result<Vec<ApiKey>>;
    /// Turn a key off (`at`) or back on (`None`); false when there is no
    /// such key.
    fn set_key_revoked(&self, user: i64, id: i64, at: Option<i64>) -> Result<bool>;
    /// Whose key it is and what it is for, noting that it was used.
    fn use_key(&self, hash: &[u8; 32], now: i64) -> Result<Option<User>>;
}

/// Which users to list.
#[derive(Clone, Debug, Default)]
pub struct UserFilter {
    /// Text the email address contains.
    pub query: String,
    /// The place of the last user's role in [`Role::ALL`], and their id.
    pub after: Option<(i64, i64)>,
    /// How many.
    pub limit: usize,
}

/// The people who may use the server, in the database. One who was
/// removed counts as gone, except where it says otherwise.
pub trait Users {
    /// Whose links `user` sees, by id: their own, or those of the team, with
    /// everyone who was removed from it.
    fn sharing(&self, user: &User) -> Result<Vec<i64>>;
    /// A page of users, by role and then by id.
    fn users(&self, filter: &UserFilter) -> Result<Vec<UserInfo>>;
    /// One of them.
    fn user(&self, id: i64) -> Result<Option<UserInfo>>;
    /// Store someone, or bring back a removed address without its keys;
    /// `None` when the address is taken or suspended.
    fn add_user(
        &self,
        email: &str,
        role: Role,
        password_hash: &str,
        now: i64,
    ) -> Result<Option<UserInfo>>;
    /// Change the role of `id`; false when `by` is no administrator any
    /// more, or there is no such user.
    fn set_role(&self, by: i64, id: i64, role: Role) -> Result<bool>;
    /// Remove a user and end their sessions; false as for
    /// [`Users::set_role`].
    fn remove_user(&self, by: i64, id: i64, now: i64) -> Result<bool>;
    /// The role of someone removed at `since` or later.
    fn restorable(&self, id: i64, since: i64) -> Result<Option<Role>>;
    /// Bring back someone removed.
    fn restore_user(&self, id: i64) -> Result<()>;
}

/// Custom domains in the database.
pub trait Domains {
    /// Every verified host with its domain id, the main one included.
    fn verified_hosts(&self) -> Result<Vec<(String, i64)>>;
    /// The domains `user` or their team has, oldest first.
    fn domains(&self, user: &User) -> Result<Vec<Domain>>;
    /// Store an unverified domain; `None` when the account has it.
    fn insert_domain(&self, user: i64, host: &str, token: &str) -> Result<Option<Domain>>;
    /// Note why a DNS check did not verify a domain.
    fn set_domain_problem(&self, id: i64, now: i64, problem: &str) -> Result<()>;
    /// Who has verified `host`, as they see it.
    fn domain_holder(&self, host: &str) -> Result<Option<Domain>>;
    /// Verify a domain, taking it from the account that had it.
    fn take_domain(&self, id: i64, now: i64, problem: &str) -> Result<()>;
    /// Remove a domain no link uses.
    fn delete_domain(&self, id: i64) -> Result<()>;
}

/// A delivery that is due.
#[derive(Clone, Debug, Default)]
pub struct DueDelivery {
    /// Its id.
    pub id: i64,
    /// Where to.
    pub url: String,
    /// What to sign it with.
    pub secret: String,
    /// How often it was tried.
    pub attempts: i32,
    /// The link's code; empty for a test.
    pub code: String,
    /// The link's host.
    pub host: String,
    /// The link's id.
    pub link_id: i64,
    /// The milestone.
    pub clicks: i64,
    /// When it was reached.
    pub reached_at: i64,
}

/// What became of one try.
#[derive(Clone, Debug, Default)]
pub struct Attempt {
    /// The delivery.
    pub id: i64,
    /// The answer's status; 0 for none.
    pub status: i32,
    /// What went wrong; empty when it was delivered.
    pub error: String,
    /// When to try again.
    pub next_at: Option<i64>,
}

/// Webhooks and their deliveries in the database.
pub trait Hooks {
    /// Store a webhook; `None` when the account has that address.
    fn insert_hook(&self, user: i64, url: &str, secret: &str, now: i64) -> Result<Option<Webhook>>;
    /// The webhooks `user` or their team has, newest first.
    fn hooks(&self, user: &User) -> Result<Vec<Webhook>>;
    /// Turn a webhook off (`at`) or back on (`None`).
    fn set_hook_deleted(&self, user: &User, id: i64, at: Option<i64>) -> Result<bool>;
    /// The last 50 deliveries to those, newest first.
    fn deliveries(&self, user: &User) -> Result<Vec<Delivery>>;
    /// Queue a test message; false when there is no such webhook.
    fn queue_test(&self, user: &User, webhook: i64, now: i64) -> Result<bool>;
    /// Queue a failed delivery again; false when there is none.
    fn requeue(&self, user: &User, delivery: i64, now: i64) -> Result<bool>;
    /// Deliveries due by `now`.
    fn due(&self, now: i64, limit: i64) -> Result<Vec<DueDelivery>>;
    /// Note a try.
    fn attempted(&self, attempt: &Attempt, now: i64) -> Result<()>;
}

/// The whole database.
pub trait Store: Links + Accounts + Users + Domains + Hooks + Reports + Send + Sync {}
impl<T: Links + Accounts + Users + Domains + Hooks + Reports + Send + Sync> Store for T {}

/// Reads click history.
pub trait ClickStats: Send + Sync {
    /// The clicks of `link` over `days` days ending today.
    fn stats(&self, link: &LinkRow, days: i32, now: i64) -> Result<Stats>;
    /// Clicks on each of the last `days` days for each of `links`.
    fn recent(&self, links: &[i64], days: i32, now: i64) -> Result<Vec<Vec<i64>>>;
    /// Clicks on all links of `owners` in the last `days` days.
    fn total(&self, owners: &[i64], days: i32, now: i64) -> Result<i64>;
}

/// What is known about an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nobody reported it.
    Good,
    /// It was reported.
    Bad,
    /// It, or an address asked about with it, may be bad; there was no
    /// time to find out.
    Unsure,
    /// The outside service was not asked, or does not answer.
    Unknown,
}

/// Whom to ask about an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Only what this server has.
    Lists,
    /// The outside service too, if there is one, while a person waits.
    Quick,
    /// The outside service too, for as long as it takes.
    Patient,
}

/// Knows bad addresses.
pub trait Safety: Send + Sync {
    /// What is known about each of `urls`.
    fn check(&self, urls: &[&str], ask: Ask) -> Vec<Verdict>;
    /// The admin's rule for a host: whether links may lead there.
    fn site(&self, host: &str) -> Option<bool>;
    /// Replace the admin's rules.
    fn set_sites(&self, sites: Vec<(String, bool)>);
    /// What addresses are checked against.
    fn checkers(&self) -> Vec<Checker>;
}

/// A link for the admin to judge.
#[derive(Clone, Debug, Default)]
pub struct Reviewed {
    /// The link.
    pub link: LinkRow,
    /// Its owner's address; empty for none.
    pub owner: String,
    /// Whether its owner is an admin.
    pub owner_is_admin: bool,
    /// How many visitors reported it.
    pub reports: i64,
    /// When the last one did.
    pub reported_at: i64,
}

/// What visitors reported and the admin decided, in the database.
pub trait Reports {
    /// Note that a visitor reported a link. The same visitor counts once.
    fn report(&self, link: i64, visitor: &[u8; 32], now: i64) -> Result<()>;
    /// Links that were reported, the most reported first, then those the
    /// admin blocked.
    fn reviews(&self, limit: i64) -> Result<Vec<Reviewed>>;
    /// The link at `code` on a domain, for the admin.
    fn review_at(&self, domain_id: i64, code: &str) -> Result<Option<Reviewed>>;
    /// How many links were reported and wait for the admin.
    fn waiting(&self) -> Result<i64>;
    /// Block a link or let it go, and drop its reports; returns its
    /// domain and code.
    fn set_removed(&self, id: i64, removed: bool) -> Result<Option<(i64, String)>>;
    /// Suspend an account and end its sessions, or let it back; false
    /// when there is none, or it is an admin's.
    fn set_suspended(&self, user: i64, at: Option<i64>) -> Result<bool>;
    /// The suspended accounts, the last one first.
    fn suspended(&self) -> Result<Vec<Suspended>>;
    /// The admin's rules, by name.
    fn sites(&self) -> Result<Vec<SiteRule>>;
    /// Set the rule for a site, or remove it.
    fn set_site(&self, host: &str, allowed: Option<bool>) -> Result<()>;
}

/// The disk with the server's data.
pub trait Disk: Send + Sync {
    /// The folder's whole path.
    fn folder(&self) -> String;
    /// The room on it; `None` when not known.
    fn space(&self) -> Option<Space>;
}

/// The room on a disk, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    /// What the server can still use.
    pub free: i64,
    /// What the whole disk holds.
    pub total: i64,
}

/// Knows what the server uses of its machine.
pub trait Meter: Send + Sync {
    /// What it uses, with the samples taken after `after`.
    fn read(&self, after: i64) -> Metrics;
}

/// Knows the releases of this program.
pub trait Releases: Send + Sync {
    /// What is known now, but for the admin's own setting.
    fn known(&self) -> VersionInfo;
    /// Ask which release is the newest. A failure is part of what is
    /// known then.
    fn check(&self);
    /// Ask the updater, which may change this program, to install the
    /// newest release. It answers by starting the server again.
    fn install(&self) -> Result<()>;
}

/// Looks up DNS.
pub trait Dns: Send + Sync {
    /// The TXT records of `name`.
    fn txt(&self, name: &str) -> Result<Vec<String>>;
}

/// What the redirects remember.
pub trait RouteCache: Send + Sync {
    /// Forget a link that changed.
    fn forget(&self, domain_id: i64, code: &str);
    /// Forget every link.
    fn forget_all(&self);
    /// The domain a `Host` names.
    fn domain(&self, host: &str) -> Option<i64>;
    /// Read the verified hosts again.
    fn hosts_changed(&self);
}
