use std::collections::HashMap;

use kakarot::{Code, Error, Result};

use super::ports::{Ask, LinkFilter, LinkRow, Verdict};
use super::{Core, field, missing, password};
use crate::domain::{
    GetQrCode, GetStats, ImportLinks, Imported, ImportedRow, Link, LinkPage, ListLinks,
    MAX_PASSWORD, Overview, QrCode, ShortenLink, Stats, Target, TargetList, UpdateLink, User,
    check_alias, check_target, check_targets, check_weight, is_shortener, now, random_code,
    url_host,
};

/// Days of clicks shown beside each link in a list.
const RECENT_DAYS: i32 = 14;
/// The days statistics cover when nobody says.
const STATS_DAYS: i32 = 30;

fn status(row: &LinkRow, now: i64) -> &'static str {
    if row.is_blocked || row.is_removed {
        "blocked"
    } else if row.is_expired(now) {
        "expired"
    } else {
        "active"
    }
}

pub(super) fn to_link(core: &Core, row: LinkRow, recent: Vec<i64>) -> Link {
    Link {
        status: status(&row, now()).to_owned(),
        short_url: core.site.short_url(&row.host, &row.code),
        id: row.id,
        code: row.code,
        host: row.host,
        url: row.url,
        clicks: row.clicks,
        expires_at: row.expires_at.unwrap_or(0),
        has_password: row.password_hash.is_some(),
        created_at: row.created_at,
        weight: row.weight,
        targets: row.targets,
        recent,
    }
}

/// Refuse a link with an address that is, or may be, bad. Says whether
/// all are known to be good.
fn judge(verdicts: &[Verdict]) -> Result<bool> {
    let first = |bad| verdicts.iter().position(|v| *v == bad);
    if let Some(i) = first(Verdict::Bad) {
        return Err(field(
            &url_field(i),
            "That address was reported as unsafe, so it can\u{2019}t be shortened.",
        ));
    }
    if let Some(i) = first(Verdict::Unsure) {
        return Err(field(
            &url_field(i),
            "We couldn\u{2019}t finish checking that address. Try again in a minute.",
        ));
    }
    Ok(first(Verdict::Unknown).is_none())
}

/// What is known about each address of a link.
fn ask(core: &Core, row: &LinkRow) -> Vec<Verdict> {
    let urls: Vec<&str> = row.urls().collect();
    core.safety.check(&urls, Ask::Quick)
}

/// What new links are checked against, read once for a whole import.
struct Known {
    /// Every verified host, which no link may lead to.
    hosts: Vec<String>,
    /// The caller's verified domains.
    mine: HashMap<String, i64>,
}

fn known(core: &Core, who: Option<&User>) -> Result<Known> {
    let mine = match who {
        Some(u) => core.store.domains(u.id)?,
        None => Vec::new(),
    };
    Ok(Known {
        hosts: core
            .store
            .verified_hosts()?
            .into_iter()
            .map(|(h, _)| h)
            .collect(),
        mine: mine
            .into_iter()
            .filter(|d| d.verified)
            .map(|d| (d.host, d.id))
            .collect(),
    })
}

/// Check an address and return its normal form. A link to a short link
/// would hide where it leads, and could go round in circles.
fn destination(core: &Core, known: &Known, raw: &str, name: &str) -> Result<String> {
    let url = check_target(raw, name)?;
    let host = url_host(&url);
    let short = |h: &String| {
        h.split(':')
            .next()
            .unwrap_or_default()
            .eq_ignore_ascii_case(&host)
    };
    if known.hosts.iter().any(short) {
        return Err(field(name, "That link is already short."));
    }
    if is_shortener(&host) && core.safety.site(&host).is_none() {
        return Err(field(
            name,
            "That link is already short. Use the address it leads to.",
        ));
    }
    Ok(url)
}

/// What errors call the address at `i` among a link's: its own, then its
/// targets'.
fn url_field(i: usize) -> String {
    match i.checked_sub(1) {
        None => "url".to_owned(),
        Some(target) => format!("targets[{target}].url"),
    }
}

fn destinations(core: &Core, known: &Known, targets: TargetList) -> Result<Vec<Target>> {
    check_targets(&targets.items)?;
    let some = |s: Option<String>| s.filter(|s| !s.is_empty());
    targets
        .items
        .into_iter()
        .enumerate()
        .map(|(i, t)| {
            Ok(Target {
                url: destination(core, known, &t.url, &url_field(i + 1))?,
                country: some(t.country),
                device: some(t.device),
                weight: Some(t.weight.unwrap_or(1)),
                id: t.id,
            })
        })
        .collect()
}

fn end(at: i64) -> Result<Option<i64>> {
    match at {
        0 => Ok(None),
        at if at > now() => Ok(Some(at)),
        _ => Err(field("expires_at", "Choose an end date in the future.")),
    }
}

fn hash_password(password: &str) -> Result<Option<String>> {
    if password.is_empty() {
        return Ok(None);
    }
    if password.len() > MAX_PASSWORD {
        return Err(field("password", "Use at most 256 characters."));
    }
    password::hash(password).map(Some)
}

/// Every check on a new link but the blocklists, which take many at once.
fn draft(core: &Core, known: &Known, who: Option<&User>, input: ShortenLink) -> Result<LinkRow> {
    let url = destination(core, known, &input.url, "url")?;
    let alias = input.alias.unwrap_or_default();
    if !alias.is_empty() {
        check_alias(&alias)?;
    }
    let host = input.host.unwrap_or_default().to_ascii_lowercase();
    let password = input.password.unwrap_or_default();
    let targets = input.targets.unwrap_or_default();
    if who.is_none() && !(host.is_empty() && password.is_empty() && targets.items.is_empty()) {
        return Err(Error::new(
            Code::UNAUTHORIZED,
            "Sign in to use a password, a domain or more than one address.",
        ));
    }
    let main = host.is_empty() || host == core.site.host;
    let domain_id = if main {
        1
    } else {
        let problem = || field("host", format!("{host} isn\u{2019}t one of your domains."));
        known.mine.get(&host).copied().ok_or_else(problem)?
    };
    check_weight(input.weight, "weight")?;
    let request_id = input.request_id.filter(|r| !r.is_empty());
    if request_id.as_ref().is_some_and(|r| r.len() > 64) {
        return Err(field("request_id", "Use at most 64 characters."));
    }
    Ok(LinkRow {
        domain_id,
        host: if main { core.site.host.clone() } else { host },
        code: alias,
        url,
        weight: input.weight.unwrap_or(1),
        owner: who.map(|u| u.id),
        expires_at: end(input.expires_at.unwrap_or(0))?,
        password_hash: hash_password(&password)?,
        created_at: now(),
        targets: destinations(core, known, targets)?,
        request_id: request_id.filter(|_| who.is_some()),
        ..LinkRow::default()
    })
}

fn insert(core: &Core, mut row: LinkRow) -> Result<LinkRow> {
    if row.code.is_empty() {
        // 3.5 trillion codes: a second clash in a row means something
        // else is wrong.
        for _ in 0..5 {
            row.code = random_code();
            if let Some(made) = core.store.insert_link(&row)? {
                return Ok(made);
            }
        }
        return Err(Error::internal_msg("no free code"));
    }
    let made = core.store.insert_link(&row)?;
    let made = made.ok_or_else(|| {
        let m = format!("{}/{} is taken. Try another name.", row.host, row.code);
        Error::conflict(m.clone()).with_field("alias", m)
    })?;
    // The code may be remembered as missing.
    core.routes.forget(made.domain_id, &made.code);
    Ok(made)
}

/// Make a short link.
///
/// # Errors
/// When something in the request is wrong, or the code is taken.
pub fn shorten(core: &Core, who: Option<&User>, input: ShortenLink) -> Result<Link> {
    let row = draft(core, &known(core, who)?, who, input)?;
    // Links can still be made while Safe Browsing is unreachable; they
    // are checked as soon as it is back.
    judge(&ask(core, &row))?;
    Ok(to_link(core, insert(core, row)?, Vec::new()))
}

/// Make many links; one that fails does not stop the others.
///
/// # Errors
/// When the database fails before any link is made.
pub fn import(core: &Core, user: &User, input: ImportLinks) -> Result<Imported> {
    let known = known(core, Some(user))?;
    let drafts: Vec<Result<LinkRow>> = input
        .links
        .into_iter()
        .map(|l| draft(core, &known, Some(user), l))
        .collect();
    let urls: Vec<&str> = drafts.iter().flatten().flat_map(LinkRow::urls).collect();
    let mut checked = core.safety.check(&urls, Ask::Quick).into_iter();
    let mut verdicts = Vec::with_capacity(drafts.len());
    for d in &drafts {
        let n = d.as_ref().map_or(0, |d| d.urls().count());
        let all: Vec<_> = checked.by_ref().take(n).collect();
        verdicts.push(judge(&all));
    }
    let rows = drafts.into_iter().zip(verdicts).map(|(draft, verdict)| {
        let made = draft
            .and_then(|d| verdict.map(|_| d))
            .and_then(|d| insert(core, d));
        match made {
            Ok(row) => ImportedRow {
                short_url: core.site.short_url(&row.host, &row.code),
                error: String::new(),
            },
            Err(e) => ImportedRow {
                short_url: String::new(),
                error: if e.is(Code::INTERNAL) {
                    "Something went wrong. Try this one again.".into()
                } else {
                    e.message
                },
            },
        }
    });
    Ok(Imported {
        rows: rows.collect(),
    })
}

fn find(core: &Core, user: &User, id: i64) -> Result<LinkRow> {
    core.store.link(user.id, id)?.ok_or_else(|| missing("link"))
}

/// Read a link.
///
/// # Errors
/// When the caller has no such link.
pub fn get_link(core: &Core, user: &User, id: i64) -> Result<Link> {
    Ok(to_link(core, find(core, user, id)?, Vec::new()))
}

/// Change a link.
///
/// # Errors
/// When the caller has no such link, or something in the request is
/// wrong.
pub fn update_link(core: &Core, user: &User, input: UpdateLink) -> Result<Link> {
    let mut row = find(core, user, input.id)?;
    check_weight(input.weight, "weight")?;
    let moved = input.url.is_some() || input.targets.is_some();
    if moved {
        let known = known(core, Some(user))?;
        if let Some(url) = input.url {
            // One that stays may be older than a rule against it.
            if url != row.url {
                row.url = destination(core, &known, &url, "url")?;
            }
        }
        if let Some(targets) = input.targets {
            row.targets = destinations(core, &known, targets)?;
        }
        let good = judge(&ask(core, &row))?;
        // Without an answer, a blocked link waits for the next scan.
        row.is_blocked &= !good;
    }
    if let Some(at) = input.expires_at
        && at != row.expires_at.unwrap_or(0)
    {
        row.expires_at = end(at)?;
    }
    if let Some(p) = input.password {
        row.password_hash = hash_password(&p)?;
    }
    row.weight = input.weight.unwrap_or(row.weight);
    let row = core.store.update_link(&row)?;
    core.routes.forget(row.domain_id, &row.code);
    Ok(to_link(core, row, Vec::new()))
}

/// Delete a link, or bring it back within a day.
///
/// # Errors
/// When the caller has no such link.
pub fn set_deleted(core: &Core, user: &User, id: i64, deleted: bool) -> Result<()> {
    let at = deleted.then(now);
    let Some((domain, code)) = core.store.set_deleted(user.id, id, at)? else {
        return Err(missing("link"));
    };
    core.routes.forget(domain, &code);
    Ok(())
}

/// List the caller's links.
///
/// # Errors
/// When the cursor is not one this returned, or the database fails.
pub fn list_links(core: &Core, user: &User, input: &ListLinks) -> Result<LinkPage> {
    let limit = if input.limit == 0 {
        50
    } else {
        i64::from(input.limit)
    };
    let after = if input.cursor.is_empty() {
        None
    } else {
        let parts = input.cursor.split_once('.');
        let ids = parts.and_then(|(c, id)| Some((c.parse().ok()?, id.parse().ok()?)));
        Some(ids.ok_or_else(|| field("cursor", "is not a cursor"))?)
    };
    let mut rows = core.store.list_links(&LinkFilter {
        owner: user.id,
        query: input.query.trim().to_owned(),
        status: input.status.clone(),
        by_clicks: input.sort == "clicks",
        after,
        limit: limit + 1,
        now: now(),
    })?;
    let more = rows.len() as i64 > limit;
    rows.truncate(usize::try_from(limit).unwrap_or(0));
    let next = match rows.last() {
        Some(last) if more => format!("{}.{}", last.clicks, last.id),
        _ => String::new(),
    };
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let recent = core.clicks.recent(&ids, RECENT_DAYS, now())?;
    let links = rows
        .into_iter()
        .zip(recent)
        .map(|(row, recent)| to_link(core, row, recent));
    Ok(LinkPage {
        links: links.collect(),
        next,
    })
}

/// The numbers above the list of links.
///
/// # Errors
/// When the database fails.
pub fn overview(core: &Core, user: &User) -> Result<Overview> {
    let (mut o, top) = core.store.overview(user.id)?;
    o.clicks_30d = core.clicks.total(user.id, 30, now())?;
    o.top_link = top
        .map(|t| format!("{}/{}", t.host, t.code))
        .unwrap_or_default();
    Ok(o)
}

/// The clicks of a link.
///
/// # Errors
/// When the caller has no such link.
pub fn stats(core: &Core, user: &User, input: &GetStats) -> Result<Stats> {
    let row = find(core, user, input.id)?;
    let days = if input.days == 0 {
        STATS_DAYS
    } else {
        input.days
    };
    core.clicks.stats(&row, days.min(row.retention_days), now())
}

/// Draw a QR code.
///
/// # Errors
/// When there cannot be a link at that address.
pub fn qr_code(core: &Core, input: &GetQrCode) -> Result<QrCode> {
    let ok = !input.code.is_empty()
        && input.code.len() <= 32
        && input
            .code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !ok {
        return Err(field("code", "is not a short link\u{2019}s ending"));
    }
    let host = if input.host.is_empty() {
        &core.site.host
    } else {
        &input.host
    };
    if !core.store.verified_hosts()?.iter().any(|(h, _)| h == host) {
        return Err(field("host", "is not a domain of this server"));
    }
    let code = qrcode::QrCode::new(core.site.short_url(host, &input.code))
        .map_err(|e| Error::internal_msg(e.to_string()))?;
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .build();
    Ok(QrCode { svg })
}
