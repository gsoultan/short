//! Blocklists: a file of bad sites, and Google Safe Browsing when there
//! is a key for it.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};

use kakarot::Result;
use kinetio_http::json::{FromJson, from_slice};
use ureq::Agent;

use crate::domain::url_host;
use crate::usecase::ports::Safety;

const SAFE_BROWSING: &str = "https://safebrowsing.googleapis.com/v5/urls:search";
/// The most addresses one Safe Browsing call takes.
const BATCH: usize = 50;
/// How long all calls for one check may take.
const BUDGET: Duration = Duration::from_secs(5);

#[derive(Default)]
struct List {
    /// Bad host names; a name below one is bad too.
    hosts: HashSet<Box<str>>,
    /// Bad single addresses.
    urls: HashSet<Box<str>>,
    modified: Option<SystemTime>,
}

impl List {
    /// One entry a line: a host name, an address, or a line of a hosts
    /// file (`0.0.0.0 bad.example`). `#` starts a comment.
    fn parse(text: &str) -> List {
        let mut list = List::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default();
            let Some(entry) = line.split_whitespace().last() else {
                continue;
            };
            if entry.contains("://") {
                if let Ok(u) = url::Url::parse(entry) {
                    list.urls.insert(u.as_str().into());
                }
            } else {
                list.hosts
                    .insert(entry.trim_matches('.').to_ascii_lowercase().into());
            }
        }
        list
    }

    fn has(&self, url: &str) -> bool {
        if self.urls.contains(url) {
            return true;
        }
        let host = url_host(url);
        let mut name = host.as_str();
        loop {
            if self.hosts.contains(name) {
                return true;
            }
            match name.split_once('.') {
                Some((_, parent)) => name = parent,
                None => return false,
            }
        }
    }
}

/// The blocklists.
pub struct Blocklists {
    file: Option<PathBuf>,
    list: RwLock<Arc<List>>,
    google: Option<(Agent, String)>,
}

#[derive(FromJson)]
struct Found {
    threats: Option<Vec<Threat>>,
}

#[derive(FromJson)]
struct Threat {}

impl Blocklists {
    /// Use the list in `file` and the Safe Browsing `key`, either of which
    /// may be missing.
    ///
    /// # Errors
    /// When the file cannot be read.
    pub fn new(file: Option<PathBuf>, key: Option<String>) -> Result<Blocklists> {
        let lists = Blocklists {
            file,
            list: RwLock::default(),
            google: key.map(|k| (Agent::new_with_defaults(), k)),
        };
        lists.reload()?;
        Ok(lists)
    }

    fn current(&self) -> Arc<List> {
        self.list
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Read the file again if it changed; says whether it did.
    ///
    /// # Errors
    /// When the file cannot be read. The list from before stays in use.
    pub fn reload(&self) -> Result<bool> {
        let Some(path) = &self.file else {
            return Ok(false);
        };
        let failed = |e: std::io::Error| {
            kakarot::Error::internal_msg(format!("read the blocklist {}: {e}", path.display()))
        };
        let modified = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .map_err(failed)?;
        if self.current().modified == Some(modified) {
            return Ok(false);
        }
        let mut list = List::parse(&String::from_utf8_lossy(
            &std::fs::read(path).map_err(failed)?,
        ));
        list.modified = Some(modified);
        *self.list.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(list);
        Ok(true)
    }

    /// Mark in `out` which of `urls` Safe Browsing knows. Its answer names
    /// parts of addresses, not which address they belong to, so a batch
    /// with a match is split until the match stands alone.
    fn ask_google(
        google: &(Agent, String),
        end: Instant,
        urls: &[&str],
        out: &mut [bool],
    ) -> Result<()> {
        if urls.is_empty() {
            return Ok(());
        }
        let (agent, key) = google;
        let mut request = agent
            .get(SAFE_BROWSING)
            .query("alt", "json")
            .query("key", key)
            .config()
            .timeout_global(Some(end.saturating_duration_since(Instant::now())))
            .build();
        for u in urls {
            request = request.query("urls", u);
        }
        let fail = |e: ureq::Error| {
            // The error can hold the address, and with it the key.
            let e = e.to_string().replace(key.as_str(), "…");
            kakarot::Error::internal_msg(format!("ask Safe Browsing: {e}"))
        };
        let body = request
            .call()
            .map_err(fail)?
            .body_mut()
            .read_to_vec()
            .map_err(fail)?;
        let found: Found = from_slice(&body).map_err(|e| {
            kakarot::Error::internal_msg(format!("read the Safe Browsing answer: {e}"))
        })?;
        if found.threats.is_none_or(|t| t.is_empty()) {
            return Ok(());
        }
        if let [only] = out {
            *only = true;
            return Ok(());
        }
        let half = urls.len() / 2;
        let ((a, b), (x, y)) = (urls.split_at(half), out.split_at_mut(half));
        Self::ask_google(google, end, a, x)?;
        Self::ask_google(google, end, b, y)
    }
}

impl Safety for Blocklists {
    fn check(&self, urls: &[&str], online: bool) -> Vec<Option<bool>> {
        let list = self.current();
        let clean = self.google.is_none().then_some(false);
        let mut out: Vec<Option<bool>> = urls
            .iter()
            .map(|u| if list.has(u) { Some(true) } else { clean })
            .collect();
        let Some(google) = self.google.as_ref().filter(|_| online) else {
            return out;
        };
        let end = Instant::now() + BUDGET;
        for (urls, out) in urls.chunks(BATCH).zip(out.chunks_mut(BATCH)) {
            let mut found = vec![false; urls.len()];
            // The rest would most likely fail too, and somebody waits.
            if let Err(e) = Self::ask_google(google, end, urls, &mut found) {
                eprintln!("safe browsing: {e}");
                break;
            }
            for (o, f) in out.iter_mut().zip(found) {
                *o = Some(f || *o == Some(true));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists() {
        let l =
            List::parse("# bad\nBad.example\n0.0.0.0 ads.example # x\nhttps://ok.example/bad\n\n");
        for bad in [
            "https://bad.example/x",
            "http://www.bad.example/",
            "https://ads.example/",
            "https://ok.example/bad",
        ] {
            assert!(l.has(bad), "{bad}");
        }
        for ok in [
            "https://notbad.example/",
            "https://ok.example/",
            "https://example/",
        ] {
            assert!(!l.has(ok), "{ok}");
        }
    }

    #[test]
    fn reloads_when_changed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("list");
        std::fs::write(&file, "one.example").unwrap();
        let b = Blocklists::new(Some(file.clone()), None).unwrap();
        assert!(!b.reload().unwrap());
        std::fs::write(&file, "two.example").unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(b.reload().unwrap());
        assert_eq!(
            b.check(&["https://one.example/", "https://two.example/"], true),
            [Some(false), Some(true)]
        );
    }
}
