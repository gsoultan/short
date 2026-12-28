//! What redirects read: links kept in memory for a minute, with SQLite
//! behind them.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use kakarot::Result;
use moka::sync::Cache;

use crate::usecase::ports::{LinkRow, RouteCache, Store};

type Key = (i64, Box<str>);
type Hosts = Arc<HashMap<String, i64>>;

fn without_port(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    }
}

/// The main host may have a port, which visitors may or may not send.
fn by_name(hosts: Vec<(String, i64)>) -> Hosts {
    let name = |h: String| without_port(&h).to_ascii_lowercase();
    Arc::new(hosts.into_iter().map(|(h, id)| (name(h), id)).collect())
}

/// Links by domain and code.
pub struct Routes {
    store: Arc<dyn Store>,
    found: Cache<Key, Arc<LinkRow>>,
    /// Codes that lead nowhere, so that guessing does not reach SQLite
    /// twice.
    missing: Cache<Key, ()>,
    /// Goes up with every change, so that a link read before a change is
    /// not remembered after it.
    changes: AtomicU64,
    hosts: RwLock<Hosts>,
}

impl Routes {
    /// Remember links of `store`.
    ///
    /// # Errors
    /// When the database fails.
    pub fn new(store: Arc<dyn Store>) -> Result<Routes> {
        let hosts = by_name(store.verified_hosts()?);
        Ok(Routes {
            store,
            found: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(Duration::from_secs(60))
                .build(),
            missing: Cache::builder()
                .max_capacity(100_000)
                .time_to_live(Duration::from_secs(10))
                .build(),
            changes: AtomicU64::new(0),
            hosts: RwLock::new(hosts),
        })
    }

    /// The domain a request's `Host` names; `None` for a name that is not
    /// one of this server's, which must not show anybody's links. An
    /// address, or a name without a dot such as a container's, is the
    /// server itself.
    #[must_use]
    pub fn domain(&self, host: &str) -> Option<i64> {
        let name = without_port(host).trim_end_matches('.');
        let hosts = self.hosts.read().unwrap_or_else(PoisonError::into_inner);
        let found = if name.bytes().any(|b| b.is_ascii_uppercase()) {
            hosts.get(&name.to_ascii_lowercase())
        } else {
            hosts.get(name)
        };
        let is_ours =
            || !name.contains('.') || name.starts_with('[') || name.parse::<Ipv4Addr>().is_ok();
        found.copied().or_else(|| is_ours().then_some(1))
    }

    /// Whether `host` is a verified custom domain.
    #[must_use]
    pub fn is_custom(&self, host: &str) -> bool {
        self.domain(host).is_some_and(|id| id != 1)
    }

    /// The link at `code`, if memory knows: `Some(None)` is a code known
    /// to lead nowhere.
    #[must_use]
    pub fn remembered(&self, domain: i64, code: &str) -> Option<Option<Arc<LinkRow>>> {
        let key = (domain, code.into());
        if let Some(row) = self.found.get(&key) {
            return Some(Some(row));
        }
        self.missing.get(&key).map(|()| None)
    }

    /// The link at `code`, from the database. This blocks.
    ///
    /// # Errors
    /// When the database fails.
    pub fn load(&self, domain: i64, code: &str) -> Result<Option<Arc<LinkRow>>> {
        let before = self.changes.load(Ordering::SeqCst);
        let row = self.store.link_at(domain, code)?.map(Arc::new);
        let key: Key = (domain, code.into());
        match &row {
            Some(row) => self.found.insert(key.clone(), row.clone()),
            None => self.missing.insert(key.clone(), ()),
        }
        if self.changes.load(Ordering::SeqCst) != before {
            self.found.invalidate(&key);
            self.missing.invalidate(&key);
        }
        Ok(row)
    }
}

impl RouteCache for Routes {
    fn forget(&self, domain_id: i64, code: &str) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        let key = (domain_id, code.into());
        self.found.invalidate(&key);
        self.missing.invalidate(&key);
    }

    fn forget_all(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        self.found.invalidate_all();
    }

    fn domain(&self, host: &str) -> Option<i64> {
        Routes::domain(self, host)
    }

    fn hosts_changed(&self) {
        // On an error the old list stays, and the next change tries again.
        if let Ok(hosts) = self.store.verified_hosts() {
            *self.hosts.write().unwrap_or_else(PoisonError::into_inner) = by_name(hosts);
        }
    }
}
