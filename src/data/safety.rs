//! What is known about bad addresses: lists of sites, Google Safe Browsing
//! when there is a key for it, and the admin's own rules.

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kakarot::{Error, Result};
use kinetio_http::json::{FromJson, from_slice};
use ureq::Agent;
use url::{Host, Url};

use crate::domain::{Checker, looks_like_host, now, url_host};
use crate::usecase::ports::{Ask, Safety, Verdict};
use crate::usecase::{hex, sha256};

const SAFE_BROWSING: &str = "https://safebrowsing.googleapis.com/v5/urls:search";
/// The most addresses one Safe Browsing call takes.
const BATCH: usize = 50;
/// How long all calls for one check may take while a person waits.
const BUDGET: Duration = Duration::from_secs(5);
/// The same when nobody does.
const SCAN_BUDGET: Duration = Duration::from_secs(60);
/// The largest list that is downloaded.
const MAX_FEED: u64 = 64 << 20;
/// Starts the line of a saved list that holds its version.
const ETAG: &str = "# etag ";

#[derive(Default)]
struct List {
    /// Bad host names; a name below one is bad too.
    hosts: HashSet<Box<str>>,
    /// Bad single pages, as [`page`] writes them.
    pages: HashSet<Box<str>>,
    modified: Option<SystemTime>,
    etag: Option<String>,
}

/// A page without what does not change where it leads: the scheme, the
/// port, a last slash and the part after `#`. The query is apart.
fn page(url: &Url) -> (String, Option<&str>) {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    let path = url.path().trim_end_matches('/');
    (format!("{host}{path}"), url.query())
}

/// `name` and every name above it: `a.b.c`, `b.c`, `c`.
fn and_parents(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(name), |n| n.split_once('.').map(|(_, up)| up))
}

/// The addresses inside an address, such as where `?url=https://…` of an
/// open redirect goes on to.
fn inner(url: &Url) -> Vec<Url> {
    url.query_pairs()
        .filter(|(_, v)| v.starts_with("http://") || v.starts_with("https://"))
        .filter_map(|(_, v)| Url::parse(&v).ok())
        .collect()
}

impl List {
    /// One entry a line: a host name, an address, or a line of a hosts
    /// file (`0.0.0.0 bad.example`). `#` starts a comment. From a
    /// `stranger`, anything but whole names is left out: one wrong line
    /// must not block every `.com`.
    fn parse(text: &str, stranger: bool) -> List {
        let mut list = List::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default();
            let Some(entry) = line.split_whitespace().last() else {
                continue;
            };
            let host = if entry.contains("://") {
                let Ok(u) = Url::parse(entry) else { continue };
                let (page, query) = page(&u);
                if page.contains('/') || query.is_some() {
                    list.pages.insert(match query {
                        Some(q) => format!("{page}?{q}").into(),
                        None => page.into(),
                    });
                    continue;
                }
                page
            } else {
                let name = entry.trim_start_matches("*.").trim_matches('.');
                match Host::parse(name) {
                    Ok(Host::Domain(d)) => d,
                    _ => name.to_ascii_lowercase(),
                }
            };
            if !stranger || looks_like_host(&host) || host.parse::<Ipv4Addr>().is_ok() {
                list.hosts.insert(host.into());
            }
        }
        list
    }

    fn len(&self) -> usize {
        self.hosts.len() + self.pages.len()
    }

    fn has(&self, url: &Url) -> bool {
        let (page, query) = page(url);
        let host = page.split('/').next().unwrap_or_default();
        and_parents(host).any(|n| self.hosts.contains(n))
            || self.pages.contains(page.as_str())
            || query.is_some_and(|q| self.pages.contains(format!("{page}?{q}").as_str()))
    }
}

fn read<T: ?Sized>(lock: &RwLock<Arc<T>>) -> Arc<T> {
    lock.read().unwrap_or_else(PoisonError::into_inner).clone()
}

fn write<T: ?Sized>(lock: &RwLock<Arc<T>>, value: Arc<T>) {
    *lock.write().unwrap_or_else(PoisonError::into_inner) = value;
}

fn failed(what: &str, e: impl std::fmt::Display) -> Error {
    Error::internal_msg(format!("{what}: {e}"))
}

/// A list on the web, with a copy in the data folder for when the web is
/// away.
struct Feed {
    url: String,
    copy: PathBuf,
    list: RwLock<Arc<List>>,
    /// When it was last known to be the newest.
    checked_at: AtomicI64,
    problem: Mutex<String>,
}

impl Feed {
    fn open(url: String, folder: &Path) -> Feed {
        let copy = folder.join(hex(&sha256(&url)[..8]));
        let mut list = List::default();
        let mut checked_at = 0;
        // Without a copy, or with one that cannot be read, the first
        // refresh gets the list.
        if let Ok(text) = std::fs::read(&copy) {
            let text = String::from_utf8_lossy(&text);
            list = List::parse(&text, true);
            list.etag = text
                .lines()
                .next()
                .and_then(|l| l.strip_prefix(ETAG))
                .map(str::to_owned);
            checked_at = std::fs::metadata(&copy)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        }
        Feed {
            url,
            copy,
            list: RwLock::new(Arc::new(list)),
            checked_at: checked_at.into(),
            problem: Mutex::default(),
        }
    }

    /// Get the list if it changed; says whether it did.
    fn refresh(&self, agent: &Agent) -> Result<bool> {
        let mut request = agent.get(&self.url);
        if let Some(etag) = &read(&self.list).etag {
            request = request.header("if-none-match", etag);
        }
        let what = format!("get the list {}", self.url);
        let mut answer = request.call().map_err(|e| failed(&what, e))?;
        match answer.status().as_u16() {
            200 => {}
            304 => {
                self.checked_at.store(now(), Ordering::Relaxed);
                return Ok(false);
            }
            other => return Err(failed(&what, format!("the answer was {other}"))),
        }
        let etag = answer
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = answer
            .body_mut()
            .with_config()
            .limit(MAX_FEED)
            .read_to_vec()
            .map_err(|e| failed(&what, e))?;
        let text = String::from_utf8_lossy(&body);
        let mut list = List::parse(&text, true);
        if list.len() == 0 {
            return Err(failed(&what, "it has no sites in it"));
        }
        // Moved into place whole, so that no half of it is ever read.
        let new = self.copy.with_extension("new");
        std::fs::write(
            &new,
            format!("{ETAG}{}\n{text}", etag.as_deref().unwrap_or_default()),
        )
        .and_then(|()| std::fs::rename(&new, &self.copy))
        .map_err(|e| failed("keep a list", e))?;
        list.etag = etag;
        write(&self.list, Arc::new(list));
        self.checked_at.store(now(), Ordering::Relaxed);
        Ok(true)
    }
}

/// Where the lists come from.
#[derive(Debug, Default)]
pub struct Sources {
    /// A file of bad sites.
    pub file: Option<PathBuf>,
    /// Lists on the web.
    pub feeds: Vec<String>,
    /// The folder for copies of those.
    pub folder: PathBuf,
    /// A Safe Browsing key.
    pub google: Option<String>,
}

/// The blocklists.
pub struct Blocklists {
    file: Option<PathBuf>,
    list: RwLock<Arc<List>>,
    agent: Agent,
    feeds: Vec<Feed>,
    google: Option<Google>,
    /// The admin's rules: whether links may lead to a site.
    sites: RwLock<Arc<HashMap<String, bool>>>,
    /// Whether Safe Browsing owes an answer about some link.
    owing: AtomicBool,
}

struct Google {
    agent: Agent,
    url: String,
    key: String,
}

#[derive(FromJson)]
struct Found {
    threats: Option<Vec<Threat>>,
}

#[derive(FromJson)]
struct Threat {}

impl Blocklists {
    /// Use `sources`, any of which may be missing.
    ///
    /// # Errors
    /// When the file cannot be read, or the folder cannot be made.
    pub fn new(sources: Sources) -> Result<Blocklists> {
        if !sources.feeds.is_empty() {
            super::private_folder(&sources.folder).map_err(|e| failed("make a folder", e))?;
        }
        let agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .build();
        let feeds = sources.feeds.into_iter();
        let lists = Blocklists {
            file: sources.file,
            list: RwLock::default(),
            agent: Agent::new_with_config(agent),
            feeds: feeds.map(|u| Feed::open(u, &sources.folder)).collect(),
            google: sources.google.map(|key| Google {
                agent: Agent::new_with_defaults(),
                url: SAFE_BROWSING.to_owned(),
                key,
            }),
            sites: RwLock::default(),
            owing: AtomicBool::new(false),
        };
        lists.reload()?;
        Ok(lists)
    }

    /// Read the file again if it changed; says whether it did.
    ///
    /// # Errors
    /// When the file cannot be read. The list from before stays in use.
    pub fn reload(&self) -> Result<bool> {
        let Some(path) = &self.file else {
            return Ok(false);
        };
        let failed = |e| failed(&format!("read the blocklist {}", path.display()), e);
        let modified = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .map_err(failed)?;
        if read(&self.list).modified == Some(modified) {
            return Ok(false);
        }
        let text = std::fs::read(path).map_err(failed)?;
        let mut list = List::parse(&String::from_utf8_lossy(&text), false);
        list.modified = Some(modified);
        write(&self.list, Arc::new(list));
        Ok(true)
    }

    /// Get the lists on the web that changed; says whether any did. One
    /// that cannot be had stays as it was.
    pub fn refresh(&self) -> bool {
        let mut changed = false;
        for f in &self.feeds {
            let problem = match f.refresh(&self.agent) {
                Ok(new) => {
                    changed |= new;
                    String::new()
                }
                Err(e) => {
                    eprintln!("{e}");
                    e.to_string()
                }
            };
            *f.problem.lock().unwrap_or_else(PoisonError::into_inner) = problem;
        }
        changed
    }

    /// Whether Safe Browsing left a question open since this was last
    /// asked.
    pub fn take_owing(&self) -> bool {
        self.owing.swap(false, Ordering::Relaxed)
    }

    /// What the lists and the admin say of `url`; `None` for nothing.
    fn listed(&self, url: &Url) -> Option<bool> {
        let host = url.host_str().unwrap_or_default().trim_end_matches('.');
        self.site(host).map(|allowed| !allowed).or_else(|| {
            let bad =
                read(&self.list).has(url) || self.feeds.iter().any(|f| read(&f.list).has(url));
            bad.then_some(true)
        })
    }

    /// Ask Safe Browsing about `urls`. Its answer names parts of
    /// addresses, not which address they belong to, so a batch with a
    /// match is split until the match stands alone. What it could not
    /// answer in time stays unsure when something in it is bad.
    fn ask_google(google: &Google, end: Instant, urls: &[&str], out: &mut [Verdict]) -> Result<()> {
        if urls.is_empty() {
            return Ok(());
        }
        let key = &google.key;
        let mut request = google
            .agent
            .get(&google.url)
            .query("alt", "json")
            .query("key", key)
            .config()
            .timeout_global(Some(end.saturating_duration_since(Instant::now())))
            .build();
        for u in urls {
            request = request.query("urls", u);
        }
        // The error can hold the address, and with it the key.
        let fail = |e: ureq::Error| {
            failed(
                "ask Safe Browsing",
                e.to_string().replace(key.as_str(), "…"),
            )
        };
        let body = request
            .call()
            .map_err(fail)?
            .body_mut()
            .read_to_vec()
            .map_err(fail)?;
        let found: Found =
            from_slice(&body).map_err(|e| failed("read the Safe Browsing answer", e))?;
        if found.threats.is_none_or(|t| t.is_empty()) {
            out.fill(Verdict::Good);
            return Ok(());
        }
        if let [only] = out {
            *only = Verdict::Bad;
            return Ok(());
        }
        out.fill(Verdict::Unsure);
        let half = urls.len() / 2;
        let ((a, b), (x, y)) = (urls.split_at(half), out.split_at_mut(half));
        Self::ask_google(google, end, a, x)?;
        Self::ask_google(google, end, b, y)
    }

    /// [`Blocklists::ask_google`] for any number of addresses.
    fn ask_all(google: &Google, budget: Duration, urls: &[&str]) -> Vec<Verdict> {
        let end = Instant::now() + budget;
        let mut out = vec![Verdict::Unknown; urls.len()];
        for (urls, out) in urls.chunks(BATCH).zip(out.chunks_mut(BATCH)) {
            // The rest would most likely fail too, and somebody waits.
            if let Err(e) = Self::ask_google(google, end, urls, out) {
                eprintln!("{e}");
                break;
            }
        }
        // It works, but there was too much to ask: that is no reason to
        // let the rest through.
        if out.iter().any(|v| *v != Verdict::Unknown) {
            for v in out.iter_mut().filter(|v| **v == Verdict::Unknown) {
                *v = Verdict::Unsure;
            }
        }
        out
    }
}

impl Safety for Blocklists {
    fn check(&self, urls: &[&str], ask: Ask) -> Vec<Verdict> {
        let silent = if self.google.is_some() {
            Verdict::Unknown
        } else {
            Verdict::Good
        };
        let mut out: Vec<Verdict> = urls
            .iter()
            .map(|u| {
                let Ok(u) = Url::parse(u) else { return silent };
                match self.listed(&u) {
                    Some(true) => Verdict::Bad,
                    Some(false) => Verdict::Good,
                    None if inner(&u).iter().any(|u| self.listed(u) == Some(true)) => Verdict::Bad,
                    None => silent,
                }
            })
            .collect();
        let budget = match ask {
            Ask::Lists => return out,
            Ask::Quick => BUDGET,
            Ask::Patient => SCAN_BUDGET,
        };
        let Some(google) = &self.google else {
            return out;
        };
        let open = urls.iter().zip(&out);
        let asked: Vec<&str> = open
            .filter(|(_, v)| **v == Verdict::Unknown)
            .map(|(u, _)| *u)
            .collect();
        let mut answers = Self::ask_all(google, budget, &asked).into_iter();
        for v in out.iter_mut().filter(|v| **v == Verdict::Unknown) {
            *v = answers.next().unwrap_or(Verdict::Unknown);
            if matches!(v, Verdict::Unknown | Verdict::Unsure) {
                self.owing.store(true, Ordering::Relaxed);
            }
        }
        out
    }

    fn site(&self, host: &str) -> Option<bool> {
        let sites = read(&self.sites);
        and_parents(host).find_map(|n| sites.get(n).copied())
    }

    fn set_sites(&self, sites: Vec<(String, bool)>) {
        write(&self.sites, Arc::new(sites.into_iter().collect()));
    }

    fn checkers(&self) -> Vec<Checker> {
        let file = self.file.iter().map(|path| Checker {
            name: path.display().to_string(),
            entries: read(&self.list).len() as i64,
            ..Checker::default()
        });
        let feeds = self.feeds.iter().map(|f| Checker {
            name: url_host(&f.url),
            url: f.url.clone(),
            entries: read(&f.list).len() as i64,
            checked_at: f.checked_at.load(Ordering::Relaxed),
            failing: !f
                .problem
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty(),
        });
        let google = self.google.iter().map(|_| Checker {
            name: "Google Safe Browsing".to_owned(),
            ..Checker::default()
        });
        file.chain(feeds).chain(google).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(l: &List, url: &str) -> bool {
        l.has(&Url::parse(url).unwrap())
    }

    #[test]
    fn lists() {
        let l = List::parse(
            "# bad\nBad.example\n0.0.0.0 ads.example # x\nhttps://ok.example/bad\nhttps://ok.example/p?id=1\n\
             https://whole.example/\nbücher.example\n*.wild.example\n\n",
            false,
        );
        for bad in [
            "https://bad.example/x",
            "http://www.bad.example/",
            "http://bad.example.:8080/",
            "https://ads.example/",
            "https://ok.example/bad",
            "http://ok.example/bad/?utm=1#x",
            "https://ok.example/p?id=1#x",
            "https://whole.example/any",
            "https://xn--bcher-kva.example/",
            "https://a.wild.example/",
        ] {
            assert!(has(&l, bad), "{bad}");
        }
        for ok in [
            "https://notbad.example/",
            "https://ok.example/",
            "https://ok.example/badly",
            "https://ok.example/p?id=2",
            "https://example/",
        ] {
            assert!(!has(&l, ok), "{ok}");
        }
    }

    #[test]
    fn a_list_from_the_web_cannot_block_everything() {
        let l = List::parse("com\n<html>\n.\n203.0.114.9\nbad.example\n", true);
        assert_eq!(l.len(), 2);
        assert!(!has(&l, "https://example.com/") && has(&l, "http://203.0.114.9/x"));
    }

    fn with(sources: Sources) -> Blocklists {
        Blocklists::new(sources).unwrap()
    }

    #[test]
    fn reloads_when_changed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("list");
        std::fs::write(&file, "one.example").unwrap();
        let b = with(Sources {
            file: Some(file.clone()),
            ..Sources::default()
        });
        assert!(!b.reload().unwrap());
        std::fs::write(&file, "two.example").unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(b.reload().unwrap());
        assert_eq!(
            b.check(
                &[
                    "https://one.example/",
                    "https://two.example/",
                    "https://search.example/url?q=https%3A%2F%2Ftwo.example%2Fx",
                ],
                Ask::Quick
            ),
            [Verdict::Good, Verdict::Bad, Verdict::Bad]
        );

        // The admin has the last word, for the closest name.
        b.set_sites(vec![
            ("two.example".into(), true),
            ("bad.two.example".into(), false),
            ("one.example".into(), false),
        ]);
        assert_eq!(
            b.check(
                &[
                    "https://a.two.example/",
                    "https://x.bad.two.example/",
                    "https://one.example/"
                ],
                Ask::Lists
            ),
            [Verdict::Good, Verdict::Bad, Verdict::Bad]
        );
    }

    /// A Safe Browsing that finds something in every request with `bad`
    /// in it, and answers only `answers` times.
    fn google(answers: usize) -> Blocklists {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in listener.incoming().take(answers) {
                let (mut s, mut head, mut buf) = (s.unwrap(), Vec::new(), [0; 4096]);
                while !head.ends_with(b"\r\n\r\n") {
                    let n = s.read(&mut buf).unwrap();
                    head.extend(&buf[..n]);
                }
                let body = if String::from_utf8_lossy(&head).contains("bad") {
                    r#"{"threats":[{}]}"#
                } else {
                    "{}"
                };
                let len = body.len();
                write!(
                    s,
                    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {len}\r\n\r\n{body}"
                )
                .unwrap();
            }
        });
        let mut b = with(Sources::default());
        b.google = Some(Google {
            agent: Agent::new_with_defaults(),
            url,
            key: "key".into(),
        });
        b
    }

    #[test]
    fn what_safe_browsing_had_no_time_for_is_unsure() {
        use Verdict::{Bad, Good, Unknown, Unsure};
        let urls = [
            "https://a.example/",
            "https://b.example/bad",
            "https://c.example/",
            "https://d.example/",
        ];
        let b = google(usize::MAX);
        assert_eq!(b.check(&urls, Ask::Quick), [Good, Bad, Good, Good]);
        assert!(!b.take_owing());
        // All four, then the first half.
        assert_eq!(google(2).check(&urls, Ask::Quick), [Unsure; 4]);
        // Two whole batches, of which the second gets no answer.
        let many: Vec<String> = (0..60).map(|i| format!("https://{i}.example/")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let b = google(1);
        let all = b.check(&many, Ask::Quick);
        assert_eq!((all[49], all[50], all[59]), (Good, Unsure, Unsure));
        assert!(b.take_owing() && !b.take_owing());
        // None at all is no reason to refuse links.
        assert_eq!(google(0).check(&urls, Ask::Quick), [Unknown; 4]);
        assert_eq!(google(0).check(&urls, Ask::Lists), [Unknown; 4]);
    }
}
