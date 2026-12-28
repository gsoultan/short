//! How often one caller may do costly or guessable things.

use std::net::IpAddr;
use std::num::NonZeroU32;
use std::time::Duration;

use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use kakarot::{Code, Error, Result};
use moka::sync::Cache;

use crate::usecase::sha256;

/// Wrong passwords one visitor may enter for one link.
pub const PASSWORD_TRIES: u32 = 5;
/// How long a visitor waits after too many.
pub const PASSWORD_LOCK: Duration = Duration::from_secs(15 * 60);

/// Wrong passwords one account may get, from everywhere together, before
/// only its owner's usual addresses may go on trying.
pub const ACCOUNT_TRIES: u32 = 50;
/// How long that lasts after the last wrong one.
pub const ACCOUNT_LOCK: Duration = Duration::from_secs(60 * 60);
/// How long an address stays usual after a sign-in.
const USUAL: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// An address a caller is known by: a whole IPv6 network, since one
/// machine has all of it.
#[must_use]
pub fn caller(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let [a, b, c, d, ..] = v6.segments();
            IpAddr::from([a, b, c, d, 0, 0, 0, 0])
        }
        v4 => v4,
    }
}

fn limiter<K: std::hash::Hash + Eq + Clone>(
    per_minute: u32,
    burst: u32,
) -> DefaultKeyedRateLimiter<K> {
    let n = |n: u32| NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN);
    RateLimiter::keyed(Quota::per_minute(n(per_minute)).allow_burst(n(burst)))
}

/// The limits; one for the whole process.
pub struct Limits {
    sign_in: DefaultKeyedRateLimiter<IpAddr>,
    sign_up: DefaultKeyedRateLimiter<IpAddr>,
    setup: DefaultKeyedRateLimiter<IpAddr>,
    anonymous: DefaultKeyedRateLimiter<IpAddr>,
    create: DefaultKeyedRateLimiter<i64>,
    change: DefaultKeyedRateLimiter<i64>,
    outside: DefaultKeyedRateLimiter<i64>,
    hashes: DefaultKeyedRateLimiter<i64>,
    unlock: DefaultKeyedRateLimiter<IpAddr>,
    report: DefaultKeyedRateLimiter<IpAddr>,
    wrong: Cache<(i64, IpAddr), u32>,
    /// Wrong passwords by what [`Limits::guess`] was given.
    guesses: Cache<[u8; 32], u32>,
    /// Where accounts signed in from.
    usual: Cache<([u8; 32], IpAddr), ()>,
}

/// Names come from callers, who may send long ones.
fn short_name(name: &str) -> [u8; 32] {
    sha256(&name.trim().to_ascii_lowercase())
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            sign_in: limiter(6, 10),
            sign_up: limiter(2, 5),
            setup: limiter(10, 20),
            anonymous: limiter(5, 10),
            create: limiter(3000, 5000),
            change: limiter(120, 120),
            outside: limiter(10, 10),
            hashes: limiter(200, 200),
            // Many people may share one address, such as an office's.
            unlock: limiter(60, 120),
            report: limiter(5, 10),
            guesses: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(ACCOUNT_LOCK)
                .build(),
            usual: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(USUAL)
                .build(),
            wrong: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(PASSWORD_LOCK)
                .build(),
        }
    }
}

fn check<K: std::hash::Hash + Eq + Clone>(
    limiter: &DefaultKeyedRateLimiter<K>,
    key: &K,
    n: u32,
) -> Result<()> {
    let n = NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN);
    if matches!(limiter.check_key_n(key, n), Ok(Ok(()))) {
        return Ok(());
    }
    Err(Error::new(
        Code::new("rate_limited"),
        "That\u{2019}s too many tries. Wait a minute, then try again.",
    ))
}

impl Limits {
    /// A try to sign in from `ip`.
    ///
    /// # Errors
    /// When there were too many.
    pub fn sign_in(&self, ip: IpAddr) -> Result<()> {
        check(&self.sign_in, &caller(ip), 1)
    }

    /// A new account from `ip`.
    ///
    /// # Errors
    /// When there were too many.
    pub fn sign_up(&self, ip: IpAddr) -> Result<()> {
        check(&self.sign_up, &caller(ip), 1)
    }

    /// A setup code tried from `ip`.
    ///
    /// # Errors
    /// When there were too many.
    pub fn setup(&self, ip: IpAddr) -> Result<()> {
        check(&self.setup, &caller(ip), 1)
    }

    /// Count a password for an account before it is checked. `name` says
    /// which account, or what the password is for. The same limit holds
    /// when there is no such account, so it tells nothing.
    ///
    /// # Errors
    /// When there were too many wrong ones.
    pub fn guess(&self, name: &str) -> Result<()> {
        let name = short_name(name);
        if self.guesses.get(&name).unwrap_or(0) >= ACCOUNT_TRIES {
            return Err(Error::new(
                Code::new("rate_limited"),
                "There were too many wrong passwords for this account. Try again in an hour.",
            ));
        }
        self.guesses
            .entry(name)
            .and_upsert_with(|n| n.map_or(1, |n| n.into_value().saturating_add(1)));
        Ok(())
    }

    /// Forget the wrong passwords, after the right one.
    pub fn guessed_right(&self, name: &str) {
        self.guesses.invalidate(&short_name(name));
    }

    /// Whether `email` signed in from `ip` lately. Strangers who guess
    /// passwords cannot lock the owner out there.
    #[must_use]
    pub fn is_usual(&self, email: &str, ip: IpAddr) -> bool {
        self.usual.contains_key(&(short_name(email), caller(ip)))
    }

    /// Note that `email` signed in from `ip`.
    pub fn signed_in(&self, email: &str, ip: IpAddr) {
        self.usual.insert((short_name(email), caller(ip)), ());
    }

    /// `n` passwords an account wants hashed for its links.
    ///
    /// # Errors
    /// When there were too many.
    pub fn hashes(&self, user: i64, n: usize) -> Result<()> {
        if n == 0 {
            return Ok(());
        }
        check(&self.hashes, &user, u32::try_from(n).unwrap_or(u32::MAX))
    }

    /// A password entered at `ip` for any link.
    ///
    /// # Errors
    /// When there were too many.
    pub fn unlock(&self, ip: IpAddr) -> Result<()> {
        check(&self.unlock, &caller(ip), 1)
    }

    /// A link reported from `ip`.
    ///
    /// # Errors
    /// When there were too many.
    pub fn report(&self, ip: IpAddr) -> Result<()> {
        check(&self.report, &caller(ip), 1)
    }

    /// `n` new links by an account, or one by a visitor at `ip`.
    ///
    /// # Errors
    /// When there were too many.
    pub fn create(&self, user: Option<i64>, ip: IpAddr, n: usize) -> Result<()> {
        match user {
            Some(u) => check(&self.create, &u, u32::try_from(n).unwrap_or(u32::MAX)),
            None => check(&self.anonymous, &caller(ip), 1),
        }
    }

    /// Any other change by an account.
    ///
    /// # Errors
    /// When there were too many.
    pub fn change(&self, user: i64) -> Result<()> {
        check(&self.change, &user, 1)
    }

    /// Something that makes this server contact another one.
    ///
    /// # Errors
    /// When there were too many.
    pub fn outside(&self, user: i64) -> Result<()> {
        check(&self.outside, &user, 1)
    }

    /// Whether a visitor entered too many wrong passwords for a link.
    #[must_use]
    pub fn is_locked(&self, link: i64, ip: IpAddr) -> bool {
        self.wrong.get(&(link, caller(ip))).unwrap_or(0) >= PASSWORD_TRIES
    }

    /// Count a try before it is checked, so that many at once cannot
    /// pass the limit. Returns how many are left, or `None` when locked.
    #[must_use]
    pub fn password_try(&self, link: i64, ip: IpAddr) -> Option<u32> {
        let entry = self
            .wrong
            .entry((link, caller(ip)))
            .and_upsert_with(|n| n.map_or(1, |n| n.into_value().saturating_add(1)));
        PASSWORD_TRIES.checked_sub(entry.into_value())
    }

    /// Forget a visitor's tries, after the right password.
    pub fn password_right(&self, link: i64, ip: IpAddr) {
        self.wrong.invalidate(&(link, caller(ip)));
    }

    /// Forget callers that have been quiet.
    pub fn clean(&self) {
        for l in [
            &self.sign_in,
            &self.sign_up,
            &self.setup,
            &self.anonymous,
            &self.unlock,
            &self.report,
        ] {
            l.retain_recent();
            l.shrink_to_fit();
        }
        for l in [&self.create, &self.change, &self.outside, &self.hashes] {
            l.retain_recent();
            l.shrink_to_fit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_ipv6_network_is_one_caller() {
        let l = Limits::default();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        for i in 0..10 {
            assert!(l.sign_in(ip(&format!("2001:db8::{i}"))).is_ok());
        }
        assert!(l.sign_in(ip("2001:db8::ffff")).is_err());
        assert!(l.sign_in(ip("2001:db8:0:1::1")).is_ok());
        assert_eq!(caller(ip("::ffff:192.0.2.1")), ip("192.0.2.1"));
    }

    #[test]
    fn guesses_from_many_addresses_lock_an_account() {
        let l = Limits::default();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        l.signed_in("Ann@example.com", ip("192.0.2.1"));
        for _ in 0..ACCOUNT_TRIES {
            assert!(l.guess("ann@example.com").is_ok());
        }
        assert!(l.guess(" ANN@example.com").is_err());
        assert!(l.guess("bob@example.com").is_ok());
        assert!(l.is_usual("ann@example.com", ip("192.0.2.1")));
        assert!(!l.is_usual("ann@example.com", ip("192.0.2.2")));
        l.guessed_right("ann@example.com");
        assert!(l.guess("ann@example.com").is_ok());
    }

    #[test]
    fn hashing_is_limited() {
        let l = Limits::default();
        assert!(l.hashes(1, 200).is_ok(), "a whole import");
        assert!(l.hashes(1, 0).is_ok());
        assert!(l.hashes(1, 200).is_err());
        assert!(l.hashes(2, 1).is_ok());
    }

    #[test]
    fn passwords_lock() {
        let l = Limits::default();
        let ip = "192.0.2.1".parse().unwrap();
        for left in (0..PASSWORD_TRIES).rev() {
            assert!(!l.is_locked(1, ip));
            assert_eq!(l.password_try(1, ip), Some(left));
        }
        assert!(l.is_locked(1, ip) && !l.is_locked(2, ip));
        assert_eq!(l.password_try(1, ip), None);
        l.password_right(1, ip);
        assert!(!l.is_locked(1, ip));
    }
}
