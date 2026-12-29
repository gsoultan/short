//! What the server reads from its environment.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use kakarot::{Code, Error, Result};

use crate::domain::Site;
use crate::http::client::Trust;
use crate::usecase::Fixed;

/// The list of phishing sites used when nobody names another: MIT
/// licensed, and changed many times a day.
const PHISHING_LIST: &str =
    "https://raw.githubusercontent.com/phishdestroy/destroylist/main/list.txt";

/// Where new releases are looked for.
const RELEASES: &str = "https://api.github.com/repos/gsoultan/short";

/// The configuration.
#[derive(Clone, Debug)]
pub struct Config {
    /// Where people reach the server (`BASE_URL`).
    pub site: Site,
    /// Who may use it (`ALLOW_SIGN_UP`), where that is not left to
    /// its admin.
    pub fixed: Fixed,
    /// Where it listens (`LISTEN`).
    pub listen: SocketAddr,
    /// The folder with all its data (`DATA_DIR`).
    pub data: PathBuf,
    /// Threads that serve requests (`WORKERS`); all cores by default.
    pub workers: usize,
    /// Which proxies are believed about the visitor's address
    /// (`TRUST_PROXY`).
    pub trust_proxy: Arc<Trust>,
    /// A GeoIP country database (`GEOIP_DB`).
    pub geoip: Option<PathBuf>,
    /// A file of bad sites (`BLOCKLIST_FILE`).
    pub blocklist: Option<PathBuf>,
    /// Lists of bad sites on the web (`BLOCKLIST_URL`).
    pub blocklist_urls: Vec<String>,
    /// A Google Safe Browsing key (`SAFE_BROWSING_KEY`).
    pub safe_browsing: Option<String>,
    /// Where new releases are looked for (`UPDATE_URL`): GitHub's API for
    /// a repository, or a copy of it.
    pub releases: Option<String>,
    /// What to create to have the updater started (`UPDATE_REQUEST`).
    /// The packages set it.
    pub update_request: Option<PathBuf>,
    /// Where the updater says what went wrong (`UPDATE_PROBLEM`). The
    /// packages set it.
    pub update_problem: Option<PathBuf>,
    /// The DNS server to check domains with (`DNS_SERVER`); the system's
    /// by default.
    pub dns: Option<SocketAddr>,
    /// Whether webhooks may go to private addresses
    /// (`ALLOW_PRIVATE_WEBHOOKS`), for development.
    pub private_webhooks: bool,
    /// Where metrics and traces are sent (`OTEL_EXPORTER_OTLP_ENDPOINT`).
    pub otlp: Option<String>,
}

fn bad(name: &str, want: &str) -> Error {
    Error::new(Code::INVALID, format!("{name} must be {want}"))
}

impl Config {
    /// Read the configuration through `var`, which returns a variable's
    /// value.
    ///
    /// # Errors
    /// Which variable is wrong and what it must be.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Config> {
        let var = |name: &str| {
            var(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let flag = |name: &str| match var(name).as_deref() {
            None => Ok(None),
            Some("1" | "true" | "yes") => Ok(Some(true)),
            Some("0" | "false" | "no") => Ok(Some(false)),
            Some(_) => Err(bad(name, "1 or 0")),
        };
        let addr = |name: &str, default: Option<&str>| {
            let text = var(name).or(default.map(str::to_owned));
            text.map(|t| {
                t.parse()
                    .map_err(|_| bad(name, "an address and port, like 0.0.0.0:8080"))
            })
            .transpose()
        };

        let web =
            |u: &str| url::Url::parse(u).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));

        let base = var("BASE_URL").unwrap_or_else(|| "http://localhost:8080".to_owned());
        let wants = || bad("BASE_URL", "an address without a path, like https://sho.rt");
        let url = url::Url::parse(&base).map_err(|_| wants())?;
        let https = match url.scheme() {
            "https" => true,
            "http" => false,
            _ => return Err(wants()),
        };
        if url.path() != "/" || url.query().is_some() || !url.username().is_empty() {
            return Err(wants());
        }
        let host = url.host_str().ok_or_else(wants)?;
        let host = url
            .port()
            .map_or_else(|| host.to_owned(), |p| format!("{host}:{p}"));

        let workers = match var("WORKERS") {
            None => std::thread::available_parallelism().map_or(1, usize::from),
            Some(n) => n
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| bad("WORKERS", "a number above 0"))?,
        };
        Ok(Config {
            site: Site { host, https },
            fixed: Fixed {
                sign_up: flag("ALLOW_SIGN_UP")?,
            },
            listen: addr("LISTEN", Some("0.0.0.0:8080"))?.ok_or_else(|| bad("LISTEN", "set"))?,
            data: var("DATA_DIR").unwrap_or_else(|| "data".to_owned()).into(),
            workers,
            trust_proxy: Arc::new(match var("TRUST_PROXY") {
                None => Trust::Nobody,
                Some(t) => Trust::parse(&t).ok_or_else(|| {
                    bad(
                        "TRUST_PROXY",
                        "1, 0, or the addresses of your proxies, like 127.0.0.1,10.0.0.0/8,cloudflare",
                    )
                })?,
            }),
            geoip: var("GEOIP_DB").map(Into::into),
            blocklist: var("BLOCKLIST_FILE").map(Into::into),
            blocklist_urls: match var("BLOCKLIST_URL").as_deref() {
                Some("0") => Vec::new(),
                list => list
                    .unwrap_or(PHISHING_LIST)
                    .split(',')
                    .map(|u| {
                        let u = u.trim();
                        web(u).then(|| u.to_owned()).ok_or_else(|| {
                            bad("BLOCKLIST_URL", "0, or web addresses with commas between")
                        })
                    })
                    .collect::<Result<_>>()?,
            },
            safe_browsing: var("SAFE_BROWSING_KEY"),
            releases: match var("UPDATE_URL") {
                None => Some(RELEASES.to_owned()),
                Some(u) if u == "0" => None,
                Some(u) if web(&u) => Some(u.trim_end_matches('/').to_owned()),
                Some(_) => return Err(bad("UPDATE_URL", "0, or a web address")),
            },
            update_request: var("UPDATE_REQUEST").map(Into::into),
            update_problem: var("UPDATE_PROBLEM").map(Into::into),
            dns: addr("DNS_SERVER", None)?,
            private_webhooks: flag("ALLOW_PRIVATE_WEBHOOKS")?.unwrap_or(false),
            otlp: var("OTEL_EXPORTER_OTLP_ENDPOINT"),
        })
    }

    /// The SQLite file.
    #[must_use]
    pub fn database(&self) -> PathBuf {
        self.data.join("short.db")
    }

    /// The folder with copies of the lists of bad sites.
    #[must_use]
    pub fn lists(&self) -> PathBuf {
        self.data.join("lists")
    }

    /// The folder of click history.
    #[must_use]
    pub fn clicks(&self) -> PathBuf {
        self.data.join("clicks")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(vars: &[(&str, &str)]) -> Result<Config> {
        Config::read(|n| {
            vars.iter()
                .find(|(k, _)| *k == n)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn defaults_and_mistakes() {
        let c = read(&[]).unwrap();
        assert_eq!(
            (c.site.host.as_str(), c.site.https),
            ("localhost:8080", false)
        );
        let c = read(&[("BASE_URL", "https://Sho.rt/"), ("TRUST_PROXY", "1")]).unwrap();
        assert_eq!(c.site.short_url(&c.site.host, "x"), "https://sho.rt/x");
        assert_eq!(*c.trust_proxy, Trust::Peer);
        assert_eq!(c.blocklist_urls, [PHISHING_LIST]);
        let c = read(&[("BLOCKLIST_URL", "0")]).unwrap();
        assert!(c.blocklist_urls.is_empty());
        assert_eq!(c.releases.as_deref(), Some(RELEASES));
        assert_eq!(read(&[("UPDATE_URL", "0")]).unwrap().releases, None);
        for (k, v) in [
            ("BLOCKLIST_URL", "list.txt"),
            ("UPDATE_URL", "github"),
            ("BASE_URL", "sho.rt"),
            ("BASE_URL", "https://sho.rt/links"),
            ("LISTEN", "8080"),
            ("WORKERS", "0"),
            ("TRUST_PROXY", "maybe"),
            ("TRUST_PROXY", "0.0.0.0/0"),
        ] {
            assert!(
                read(&[(k, v)]).unwrap_err().message.starts_with(k),
                "{k}={v}"
            );
        }
    }
}
