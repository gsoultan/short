//! The domain: what a link, an account and a click are. These types are
//! also the API's messages, so a field number must never be reused.

mod account;
mod hook;
mod link;
mod metrics;
mod safety;
mod server;
mod site;
mod stats;
mod target_url;
mod user;
mod version;

pub use account::*;
pub use hook::*;
pub use link::*;
pub use metrics::*;
pub use safety::*;
pub use server::*;
pub use site::*;
pub use stats::*;
pub use target_url::{check_target, is_private_ip, looks_like_host, url_host};
pub use user::*;
pub use version::*;

/// Seconds since the Unix epoch.
#[must_use]
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// A random string of `len` base62 characters, from the system's
/// cryptographic generator.
#[must_use]
pub fn random_base62(len: usize) -> String {
    use rand::RngExt;
    const ALPHABET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut rng = rand::rng();
    (0..len)
        .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char)
        .collect()
}
