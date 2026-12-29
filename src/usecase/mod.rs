//! The rules: what each operation checks, changes and answers. They are
//! plain blocking functions over the [`ports`], so every transport and
//! test calls them the same way.

mod accounts;
mod domains;
mod hooks;
mod links;
pub mod password;
pub mod ports;
mod safety;
mod server;
mod users;
mod version;

use std::sync::{Arc, Mutex};

use hmac::{Hmac, KeyInit, Mac};
use kakarot::{Code, Error};
use sha2::{Digest, Sha256};

pub use accounts::*;
pub use domains::*;
pub use hooks::*;
pub use links::*;
pub use safety::*;
pub use server::*;
pub use users::*;
pub use version::*;

use crate::domain::Site;
use ports::{ClickStats, Disk, Dns, Meter, Releases, RouteCache, Safety, Store};

/// How long something deleted can be brought back, in seconds.
pub const UNDO_SECS: i64 = 24 * 60 * 60;

/// What the rules work with; one for the whole process.
pub struct Core {
    /// Where the server is reached.
    pub site: Site,
    /// Who may use it.
    pub access: Access,
    /// Where its data is.
    pub disk: Arc<dyn Disk>,
    /// What it uses of its machine.
    pub meter: Arc<dyn Meter>,
    /// The database.
    pub store: Arc<dyn Store>,
    /// Click history.
    pub clicks: Arc<dyn ClickStats>,
    /// Bad addresses.
    pub safety: Arc<dyn Safety>,
    /// Newer versions of this program.
    pub releases: Arc<dyn Releases>,
    /// Held by the scan, of which one runs at a time.
    pub scanning: Mutex<()>,
    /// DNS.
    pub dns: Arc<dyn Dns>,
    /// What redirects remember.
    pub routes: Arc<dyn RouteCache>,
    /// This server's random key, for domain tokens and visitor hashes.
    pub secret: [u8; 32],
    /// Whether webhooks may be sent to private addresses. Only for
    /// development.
    pub private_webhooks: bool,
}

/// The SHA-256 hash a token or key is stored as.
#[must_use]
pub fn sha256(s: &str) -> [u8; 32] {
    Sha256::digest(s.as_bytes()).into()
}

/// HMAC-SHA256 of `parts`, each preceded by its length so that no two
/// lists of parts give the same input.
#[must_use]
pub fn keyed_hash(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = hmac(key);
    for p in parts {
        mac.update(&(p.len() as u64).to_le_bytes());
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

/// An HMAC-SHA256 over a message.
#[must_use]
pub fn hmac(key: &[u8]) -> Hmac<Sha256> {
    // HMAC takes keys of any length.
    <Hmac<Sha256> as KeyInit>::new_from_slice(key).unwrap_or_else(|_| unreachable!())
}

/// `bytes` in lower-case hexadecimal.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn field(field: &str, problem: impl Into<String>) -> Error {
    let problem = problem.into();
    Error::invalid(problem.clone(), [(field, problem)])
}

fn missing(what: &str) -> Error {
    Error::new(Code::NOT_FOUND, format!("That {what} does not exist."))
}
