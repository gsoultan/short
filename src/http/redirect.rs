//! `GET /{code}`: the path that has to be fast. A remembered link is
//! answered without leaving memory; the click is queued.

use std::net::IpAddr;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use kinetio::sync::Semaphore;
use kinetio_http::{Method, Request, Response, StatusCode};
use opentelemetry::metrics::Counter;
use opentelemetry::{KeyValue, global};
use woothee::parser::Parser;

use super::client::{Trust, client_ip};
use super::pages::{self, Problem};
use crate::clicks_worker::ClickQueue;
use crate::data::clicks::Click;
use crate::data::geo::Geo;
use crate::data::routes::Routes;
use crate::domain::{MAX_PASSWORD, now, url_host};
use crate::limits::{Limits, caller};
use crate::metrics::Tally;
use crate::usecase::ports::LinkRow;
use crate::usecase::{Core, keyed_hash, password, report};

/// Answers visits to short links.
pub struct Redirects {
    /// What the usecases work with.
    pub core: Arc<Core>,
    /// Links in memory.
    pub routes: Arc<Routes>,
    /// Where clicks go.
    pub queue: Arc<ClickQueue>,
    /// Countries.
    pub geo: Arc<Geo>,
    /// Password tries.
    pub limits: Arc<Limits>,
    /// Password checks this core may do at once.
    pub hashing: Rc<Semaphore>,
    /// Which proxies are believed about the visitor's address.
    pub trust_proxy: Arc<Trust>,
    /// Counts visits, for the metrics page.
    pub visits: Tally,
    /// How visits end.
    pub outcomes: Counter<u64>,
}

/// The counter for [`Redirects::outcomes`].
#[must_use]
pub fn outcomes() -> Counter<u64> {
    global::meter("short")
        .u64_counter("short.visits")
        .with_description("Visits to short links, by outcome.")
        .build()
}

/// What a user agent says about a visitor.
#[derive(Debug, Default, PartialEq, Eq)]
struct Agent {
    device: &'static str,
    browser: String,
    is_bot: bool,
}

fn read_agent(ua: &str) -> Agent {
    let lower = ua.to_ascii_lowercase();
    let known_bot = ["facebookexternalhit", "crawler", "spider", "slurp", "preview"]
        .iter()
        .any(|b| lower.contains(b))
        // Not just "bot": there is a phone maker called Cubot.
        || lower.match_indices("bot").any(|(i, _)| !matches!(lower.as_bytes().get(i + 3), Some(b' ' | b'a'..=b'z')));
    let Some(r) = Parser::new().parse(ua) else {
        return Agent {
            is_bot: known_bot,
            ..Agent::default()
        };
    };
    let tablet = lower.contains("ipad") || (lower.contains("android") && !lower.contains("mobile"));
    let device = match r.category {
        "smartphone" | "mobilephone" if tablet => "tablet",
        "smartphone" | "mobilephone" => "phone",
        "pc" => "computer",
        _ => "",
    };
    let named = r.name != "UNKNOWN" && !known_bot;
    Agent {
        device,
        browser: if named {
            r.name.to_owned()
        } else {
            String::new()
        },
        is_bot: known_bot || r.category == "crawler",
    }
}

/// The site a visit came from, without `www.`.
fn referrer(req: &Request<'_>, own: &str) -> String {
    let host = req.header("referer").map(url_host).unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    // A visitor who just entered a password comes from the link itself.
    let own = own.split(':').next().unwrap_or_default();
    if host == own || host.len() > 100 {
        String::new()
    } else {
        host.to_owned()
    }
}

/// Where one visitor goes: the first rule for them, or their side of the
/// split. `visitor` decides the side, so the same visitor always gets the
/// same one. Returns the target's id and address.
fn choose<'a>(link: &'a LinkRow, country: &str, device: &str, visitor: u64) -> (i64, &'a str) {
    if let Some(t) = link.targets.iter().find(|t| t.matches(country, device)) {
        return (t.id.unwrap_or(0), &t.url);
    }
    let sides = || link.targets.iter().filter(|t| !t.is_rule());
    let weight = |w: i32| u64::from(w.max(0).unsigned_abs());
    let total = weight(link.weight) + sides().map(|t| weight(t.weight.unwrap_or(1))).sum::<u64>();
    let mut at = visitor % total.max(1);
    for t in sides() {
        let w = weight(t.weight.unwrap_or(1));
        if at < w {
            return (t.id.unwrap_or(0), &t.url);
        }
        at -= w;
    }
    (0, &link.url)
}

fn split_hash(h: [u8; 32]) -> (i64, u64) {
    let word = |i: usize| -> [u8; 8] { std::array::from_fn(|j| h[i * 8 + j]) };
    (i64::from_le_bytes(word(0)), u64::from_le_bytes(word(1)))
}

impl Redirects {
    fn count(&self, outcome: &'static str) {
        self.visits.add();
        self.outcomes.add(1, &[KeyValue::new("outcome", outcome)]);
    }

    /// Send a visitor on, and count the click.
    fn send(&self, req: &Request<'_>, link: &LinkRow, ip: IpAddr, status: StatusCode) -> Response {
        let ua = req.header("user-agent").unwrap_or_default();
        let agent = read_agent(ua);
        let country = self.geo.country(ip);
        let ip_text = ip.to_string();
        let parts = [
            &link.id.to_le_bytes()[..],
            ip_text.as_bytes(),
            ua.as_bytes(),
        ];
        let (visitor, side) = split_hash(keyed_hash(&self.core.secret, &parts));
        let (target, url) = choose(link, &country, agent.device, side);

        let purpose = req.header("sec-purpose").or_else(|| req.header("purpose"));
        let is_visit = req.method() != Method::Head
            && !agent.is_bot
            && purpose.is_none_or(|p| !p.contains("prefetch"));
        if is_visit {
            let since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            self.queue.push(Click {
                at: u64::try_from(since.as_nanos()).unwrap_or(u64::MAX),
                link: link.id,
                owner: link.owner.unwrap_or(0),
                retention_days: link.retention_days,
                target,
                country,
                device: agent.device,
                browser: agent.browser,
                referrer: referrer(req, &link.host),
                visitor,
            });
        }
        self.count(if is_visit { "redirect" } else { "uncounted" });
        Response::new(status)
            .header("location", url.to_owned())
            // Every visit must come here to be counted, and to see an
            // edit at once.
            .header("cache-control", "no-store")
            .body("")
    }

    /// Find the link at `code` and answer unless a visitor may go on.
    async fn open(&self, host: &str, code: &str) -> Result<Arc<LinkRow>, Response> {
        let domain = self.routes.domain(host);
        let shown = || {
            // An address of the server is shown as its name.
            let host = if domain == Some(1) {
                &self.core.site.host
            } else {
                host
            };
            format!("{host}/{code}")
        };
        let missing = || {
            self.count("missing");
            Err(pages::missing(&shown()))
        };
        if code.is_empty()
            || code.len() > 32
            || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return missing();
        }
        let Some(domain) = domain else {
            return missing();
        };
        let link = match self.routes.remembered(domain, code) {
            Some(link) => link,
            None => {
                let (routes, wanted) = (self.routes.clone(), code.to_owned());
                match kinetio::spawn_blocking(move || routes.load(domain, &wanted)).await {
                    Ok(link) => link,
                    Err(e) => {
                        eprintln!("read a link: {e}");
                        self.count("failed");
                        return Err(pages::failed(&shown()));
                    }
                }
            }
        };
        let Some(link) = link else {
            return missing();
        };
        let now = now();
        if link.is_blocked || link.is_removed {
            self.count("blocked");
            return Err(pages::blocked(&shown()));
        }
        if link.is_expired(now) {
            self.count("expired");
            return Err(pages::expired(
                &shown(),
                link.expires_at.unwrap_or(now),
                now,
            ));
        }
        Ok(link)
    }

    /// Answer `GET /{code}`.
    pub async fn visit(&self, req: &Request<'_>, code: &str) -> Response {
        let link = match self
            .open(req.header("host").unwrap_or_default(), code)
            .await
        {
            Ok(link) => link,
            Err(page) => return page,
        };
        let ip = client_ip(req, &self.trust_proxy);
        if link.password_hash.is_some() {
            self.count("password");
            let locked = self.limits.is_locked(link.id, ip);
            let problem = if locked {
                Problem::Locked
            } else {
                Problem::None
            };
            return pages::password(&format!("{}/{}", link.host, link.code), problem);
        }
        self.send(req, &link, ip, StatusCode::FOUND)
    }

    /// Answer `GET /{code}+`: say where a link leads, without going there.
    pub async fn preview(&self, req: &Request<'_>, code: &str) -> Response {
        let host = req.header("host").unwrap_or_default();
        match self.open(host, code).await {
            Ok(link) => {
                self.count("preview");
                pages::preview(&link, false)
            }
            Err(page) => page,
        }
    }

    /// Answer `POST /{code}+`, the button that reports a link.
    pub async fn report(&self, req: &Request<'_>, code: &str) -> Response {
        let host = req.header("host").unwrap_or_default();
        let link = match self.open(host, code).await {
            Ok(link) => link,
            Err(page) => return page,
        };
        // Other sites must not report links in their visitors' names.
        let is_ours = matches!(
            req.header("sec-fetch-site"),
            None | Some("same-origin" | "none")
        );
        let ip = client_ip(req, &self.trust_proxy);
        if !is_ours || self.limits.report(ip).is_err() {
            return pages::not_reported(&format!("{}/{}", link.host, link.code));
        }
        let (core, id) = (self.core.clone(), link.id);
        if let Err(e) = kinetio::spawn_blocking(move || report(&core, id, caller(ip))).await {
            eprintln!("report a link: {e}");
            return pages::failed(&format!("{}/{}", link.host, link.code));
        }
        self.count("report");
        pages::preview(&link, true)
    }

    /// Answer `POST /{code}`, the password form.
    pub async fn unlock(&self, req: &Request<'_>, code: &str) -> Response {
        let link = match self
            .open(req.header("host").unwrap_or_default(), code)
            .await
        {
            Ok(link) => link,
            Err(page) => return page,
        };
        let ip = client_ip(req, &self.trust_proxy);
        let Some(hash) = link.password_hash.clone() else {
            return self.send(req, &link, ip, StatusCode::SEE_OTHER);
        };
        let again = |problem| pages::password(&format!("{}/{}", link.host, link.code), problem);
        if self.limits.is_locked(link.id, ip) {
            return again(Problem::Locked);
        }
        let entered = url::form_urlencoded::parse(req.body())
            .find(|(k, _)| k == "password")
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default();
        if entered.is_empty() {
            return again(Problem::Empty);
        }
        // Each check is costly, and a visitor may try many links.
        if self.limits.unlock(ip).is_err() {
            return again(Problem::Busy);
        }
        let Some(left) = self.limits.password_try(link.id, ip) else {
            return again(Problem::Locked);
        };
        let right = {
            let _permit = self.hashing.acquire().await;
            entered.len() <= MAX_PASSWORD
                && kinetio::spawn_blocking(move || password::verify(&entered, Some(&hash))).await
        };
        if right {
            self.limits.password_right(link.id, ip);
            return self.send(req, &link, ip, StatusCode::SEE_OTHER);
        }
        self.count("wrong password");
        again(if left == 0 {
            Problem::Locked
        } else {
            Problem::Wrong
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Target;

    #[test]
    fn agents() {
        let device = |ua| read_agent(ua).device;
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
        assert_eq!(
            read_agent(iphone),
            Agent {
                device: "phone",
                browser: "Safari".into(),
                is_bot: false
            }
        );
        assert_eq!(
            device(
                "Mozilla/5.0 (iPad; CPU OS 16_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.0 Mobile/15E148 Safari/604.1"
            ),
            "tablet"
        );
        assert_eq!(
            device(
                "Mozilla/5.0 (Linux; Android 14; SM-X700) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36"
            ),
            "tablet"
        );
        let cubot = read_agent(
            "Mozilla/5.0 (Linux; Android 13; CUBOT NOTE 40) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36",
        );
        assert_eq!((cubot.device, cubot.is_bot), ("phone", false));
        let chrome = read_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36",
        );
        assert_eq!(
            (chrome.device, chrome.browser.as_str()),
            ("computer", "Chrome")
        );
        for bot in [
            "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
            "facebookexternalhit/1.1",
            "Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)",
            "Mozilla/5.0 (compatible; GPTBot/1.2; +https://openai.com/gptbot)",
            "WhatsApp-preview",
        ] {
            assert!(read_agent(bot).is_bot, "{bot}");
        }
        assert_eq!(read_agent(""), Agent::default());
    }

    #[test]
    fn rules_come_before_the_split() {
        let t = |id, country: &str, device: &str, weight| Target {
            id: Some(id),
            url: format!("https://{id}.example/"),
            country: Some(country.into()),
            device: Some(device.into()),
            weight: Some(weight),
        };
        let link = LinkRow {
            url: "https://main.example/".into(),
            weight: 1,
            targets: vec![t(1, "ID", "phone", 1), t(2, "", "", 3), t(3, "ID", "", 1)],
            ..LinkRow::default()
        };
        assert_eq!(choose(&link, "ID", "phone", 0).0, 1);
        assert_eq!(choose(&link, "ID", "computer", 0).0, 3);
        let mut sides = [0; 2];
        for v in 0..400 {
            sides[usize::from(choose(&link, "US", "phone", v).0 == 2)] += 1;
        }
        assert_eq!(sides, [100, 300]);
    }
}
