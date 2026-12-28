//! How often one caller may do costly or guessable things.

use std::net::IpAddr;
use std::num::NonZeroU32;
use std::time::Duration;

use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use kakarot::{Code, Error, Result};
use moka::sync::Cache;

/// Wrong passwords one visitor may enter for one link.
pub const PASSWORD_TRIES: u32 = 5;
/// How long a visitor waits after too many.
pub const PASSWORD_LOCK: Duration = Duration::from_secs(15 * 60);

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
    anonymous: DefaultKeyedRateLimiter<IpAddr>,
    create: DefaultKeyedRateLimiter<i64>,
    change: DefaultKeyedRateLimiter<i64>,
    outside: DefaultKeyedRateLimiter<i64>,
    wrong: Cache<(i64, IpAddr), u32>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            sign_in: limiter(6, 10),
            sign_up: limiter(2, 5),
            anonymous: limiter(5, 10),
            create: limiter(3000, 5000),
            change: limiter(120, 120),
            outside: limiter(10, 10),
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
        for l in [&self.sign_in, &self.sign_up, &self.anonymous] {
            l.retain_recent();
            l.shrink_to_fit();
        }
        for l in [&self.create, &self.change, &self.outside] {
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
