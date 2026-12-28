//! Keeping links safe after they are made: the scan, visitors' reports and
//! what the admin decides.

use std::net::IpAddr;
use std::sync::PoisonError;

use kakarot::{Code, Error, Result};

use super::ports::{Ask, LinkRow, Reviewed, Verdict};
use super::{Core, check_admin, field, keyed_hash, missing, to_link};
use crate::domain::{FindLink, ReviewLink, ReviewedLink, SafetyInfo, SetSite, SuspendAccount};
use crate::domain::{User, now};

/// The most links the admin is shown.
const MAX_REVIEWS: i64 = 200;

/// Check every link again, blocking those that lead somewhere bad and
/// unblocking those that no longer do. What the admin blocked stays so.
///
/// # Errors
/// When the database fails.
pub fn scan(core: &Core, mut ask: Ask) -> Result<()> {
    // An older one that ended later would bring its answers back.
    let _one = core.scanning.lock().unwrap_or_else(PoisonError::into_inner);
    let mut last = 0;
    loop {
        let links = core.store.links_after(last, 50)?;
        let Some(end) = links.last() else {
            return Ok(());
        };
        last = end.id;
        let urls: Vec<&str> = links.iter().flat_map(LinkRow::urls).collect();
        let all = core.safety.check(&urls, ask);
        if all.contains(&Verdict::Unknown) {
            // The outside service is away, and would keep every page
            // waiting.
            ask = Ask::Lists;
        }
        let mut all = all.into_iter();
        for link in &links {
            let verdicts: Vec<_> = all.by_ref().take(link.urls().count()).collect();
            // One bad address is enough; only when all are known to be
            // good is a link let go.
            let blocked = verdicts.contains(&Verdict::Bad);
            if !blocked && verdicts.iter().any(|v| *v != Verdict::Good) {
                continue;
            }
            if blocked != link.is_blocked {
                core.store.set_blocked(link.id, blocked)?;
                core.routes.forget(link.domain_id, &link.code);
            }
        }
    }
}

/// Note that the visitor at `ip` thinks a link is harmful.
///
/// # Errors
/// When the database fails.
pub fn report(core: &Core, link: i64, ip: IpAddr) -> Result<()> {
    let visitor = keyed_hash(&core.secret, &[b"report", ip.to_string().as_bytes()]);
    core.store.report(link, &visitor, now())
}

fn to_reviewed(core: &Core, r: Reviewed, by_admin: bool) -> ReviewedLink {
    ReviewedLink {
        owner_id: r.link.owner.unwrap_or(0),
        owner: r.owner,
        owner_is_admin: r.owner_is_admin,
        reports: r.reports,
        reported_at: r.reported_at,
        by_admin,
        link: Some(to_link(core, r.link, Vec::new())),
    }
}

/// What keeps this server's links safe.
///
/// # Errors
/// When the caller is no admin, or the database fails.
pub fn get_safety(core: &Core, user: &User) -> Result<SafetyInfo> {
    check_admin(core, user)?;
    let links = core.store.reviews(MAX_REVIEWS)?.into_iter();
    Ok(SafetyInfo {
        links: links
            .map(|r| {
                let by_admin = r.link.is_removed;
                to_reviewed(core, r, by_admin)
            })
            .collect(),
        sites: core.store.sites()?,
        suspended: core.store.suspended()?,
        checkers: core.safety.checkers(),
    })
}

/// Find any link by its short address.
///
/// # Errors
/// When the caller is no admin, there is no such link, or the database
/// fails.
pub fn find_link(core: &Core, user: &User, input: &FindLink) -> Result<ReviewedLink> {
    check_admin(core, user)?;
    let typed = input.short_url.trim();
    let typed = typed.split_once("://").map_or(typed, |(_, rest)| rest);
    // Without a slash it is only the ending.
    let (host, code) = typed.split_once('/').unwrap_or((&core.site.host, typed));
    let code = code.split(['?', '#', '+', '/']).next().unwrap_or_default();
    let found = match core.routes.domain(host) {
        Some(domain) => core.store.review_at(domain, code)?,
        None => None,
    };
    let found = found.ok_or_else(|| field("short_url", "There is no link at that address."))?;
    let by_admin = found.link.is_removed;
    Ok(to_reviewed(core, found, by_admin))
}

/// Block a link or let it go, and drop its reports.
///
/// # Errors
/// When the caller is no admin, there is no such link, or the database
/// fails.
pub fn review_link(core: &Core, user: &User, input: &ReviewLink) -> Result<()> {
    check_admin(core, user)?;
    let changed = core.store.set_removed(input.id, input.block)?;
    let (domain, code) = changed.ok_or_else(|| missing("link"))?;
    core.routes.forget(domain, &code);
    Ok(())
}

/// Suspend an account, with all its links, or let it back.
///
/// # Errors
/// When the caller is no admin, the account is one or does not exist, or
/// the database fails.
pub fn suspend_account(core: &Core, user: &User, input: &SuspendAccount) -> Result<()> {
    check_admin(core, user)?;
    if !core
        .store
        .set_suspended(input.user_id, input.suspend.then(now))?
    {
        return Err(Error::new(
            Code::NOT_FOUND,
            "There is no such account, or it is an admin\u{2019}s.",
        ));
    }
    core.routes.forget_all();
    Ok(())
}

/// Read the admin's rules for sites.
///
/// # Errors
/// When the database fails.
pub fn load_sites(core: &Core) -> Result<()> {
    let sites = core.store.sites()?.into_iter();
    core.safety
        .set_sites(sites.map(|s| (s.host, s.allowed)).collect());
    Ok(())
}

/// Set or remove the rule for a site. A [`scan`] applies it to the links
/// there are.
///
/// # Errors
/// When the caller is no admin, it is this server itself, or the database
/// fails.
pub fn set_site(core: &Core, user: &User, input: &SetSite) -> Result<()> {
    check_admin(core, user)?;
    let host = input
        .site()
        .ok_or_else(|| field("host", "Enter a site, like example.com."))?;
    let allowed = match input.rule.as_str() {
        "allow" => Some(true),
        "block" => Some(false),
        _ => None,
    };
    core.store.set_site(&host, allowed)?;
    load_sites(core)
}
