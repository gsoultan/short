use kakarot::{Error, Result};

use super::{Core, check_manages, field, hex, keyed_hash, missing};
use crate::domain::{AddDomain, Domain, User, looks_like_host, now};

const MAX_DOMAINS: usize = 50;

/// The account's domains.
///
/// # Errors
/// When the database fails.
pub fn list_domains(core: &Core, user: &User) -> Result<Vec<Domain>> {
    core.store.domains(user)
}

/// Add a domain, to be checked next. Adding one again gives the same DNS
/// record.
///
/// # Errors
/// When the caller may not change domains, it is not a domain, or already there.
pub fn add_domain(core: &Core, user: &User, input: &AddDomain) -> Result<Domain> {
    check_manages(user)?;
    let host = input.host.trim().to_ascii_lowercase();
    let host = host
        .strip_prefix("https://")
        .or_else(|| host.strip_prefix("http://"))
        .unwrap_or(&host);
    let host = host
        .split('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.');
    if !looks_like_host(host) {
        return Err(field("host", "Enter a domain, like go.example.com."));
    }
    let taken = || field("host", format!("{host} is already on this list."));
    if host == core.site.host {
        return Err(taken());
    }
    let all = core.store.domains(user)?;
    if all.iter().any(|d| d.host == host) {
        return Err(taken());
    }
    if all.len() >= MAX_DOMAINS {
        return Err(field("host", "You have 50 domains. Remove one first."));
    }
    let token = keyed_hash(
        &core.secret,
        &[b"domain", &user.id.to_le_bytes(), host.as_bytes()],
    );
    core.store
        .insert_domain(user.id, host, &hex(&token[..12]))?
        .ok_or_else(taken)
}

/// Look for a domain's DNS record.
///
/// # Errors
/// When the caller may not change domains, there is no such domain, or the database fails. A record that is
/// not there is an answer, in [`Domain::problem`].
pub fn check_domain(core: &Core, user: &User, id: i64) -> Result<Domain> {
    check_manages(user)?;
    let find = || -> Result<Domain> {
        let all = core.store.domains(user)?;
        all.into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| missing("domain"))
    };
    let domain = find()?;
    if domain.verified {
        return Ok(domain);
    }
    let records = core.dns.txt(&domain.record_name);
    let has = |value: &str| {
        let all = records.as_deref().unwrap_or_default();
        all.iter().any(|r| r.trim() == value)
    };
    let problem = match &records {
        Ok(_) if has(&domain.record_value) => "",
        Ok(all) if all.is_empty() => "The TXT record is missing.",
        Ok(_) => "The TXT record has another value.",
        Err(_) => "DNS didn\u{2019}t answer. Try again in a minute.",
    };
    if !problem.is_empty() {
        core.store.set_domain_problem(id, now(), problem)?;
        return find();
    }
    // Whoever controls the DNS has the domain. While both records are
    // there, it stays where it is.
    let holder = core.store.domain_holder(&domain.host)?;
    if holder.is_some_and(|h| has(&h.record_value)) {
        let m = "Another account already uses this domain.";
        core.store.set_domain_problem(id, now(), m)?;
    } else {
        let lost = "Another account now has this domain.";
        core.store.take_domain(id, now(), lost)?;
        core.routes.hosts_changed();
    }
    find()
}

/// Remove a domain no link uses.
///
/// # Errors
/// When the caller may not change domains, there is no such domain, or links use it.
pub fn remove_domain(core: &Core, user: &User, id: i64) -> Result<()> {
    check_manages(user)?;
    let all = core.store.domains(user)?;
    let domain = all
        .iter()
        .find(|d| d.id == id)
        .ok_or_else(|| missing("domain"))?;
    if domain.links > 0 {
        let (n, s) = (
            domain.links,
            if domain.links == 1 {
                "link uses"
            } else {
                "links use"
            },
        );
        return Err(Error::conflict(format!(
            "{n} {s} {}. Delete {} first.",
            domain.host,
            if n == 1 { "it" } else { "them" }
        )));
    }
    core.store.delete_domain(id)?;
    core.routes.hosts_changed();
    Ok(())
}
