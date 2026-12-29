use kakarot::Result;

use super::{Core, check_manages, field, hex, hmac, missing};
use crate::domain::{
    CreateWebhook, CreatedWebhook, Delivery, User, Webhook, check_target, now, random_base62,
};
use crate::usecase::ports::DueDelivery;
use hmac::Mac;

const MAX_HOOKS: usize = 10;

/// How long to wait after each failed try, in seconds. After the last one
/// a delivery has failed for good, so there are eight tries.
const WAITS: [i64; 7] = [
    60,
    5 * 60,
    30 * 60,
    2 * 3600,
    6 * 3600,
    12 * 3600,
    24 * 3600,
];

/// The account's webhooks.
///
/// # Errors
/// When the caller may not manage webhooks, or the database fails.
pub fn list_hooks(core: &Core, user: &User) -> Result<Vec<Webhook>> {
    check_manages(user)?;
    core.store.hooks(user)
}

/// Add a webhook.
///
/// # Errors
/// When the caller may not manage webhooks, or the address cannot be used, or is already there.
pub fn create_hook(core: &Core, user: &User, input: &CreateWebhook) -> Result<CreatedWebhook> {
    check_manages(user)?;
    if input.url.trim().is_empty() {
        return Err(field("url", "Enter the address of your server."));
    }
    let url = match check_target(&input.url, "url") {
        Ok(url) => url,
        Err(_) if core.private_webhooks && input.url.starts_with("http://") => input.url.clone(),
        Err(e) if e.message.contains("private network") => {
            let m =
                "That address is on a private network. Use one that\u{2019}s open to the internet.";
            return Err(field("url", m));
        }
        Err(e) => return Err(e),
    };
    let taken = || field("url", "That address is already on the list.");
    let all = core.store.hooks(user)?;
    if all.iter().any(|h| h.url == url) {
        return Err(taken());
    }
    if all.len() >= MAX_HOOKS {
        return Err(field("url", "You have 10 webhooks. Turn one off first."));
    }
    let secret = format!("whsec_{}", random_base62(32));
    let hook = core.store.insert_hook(user.id, &url, &secret, now())?;
    let webhook = hook.ok_or_else(taken)?;
    Ok(CreatedWebhook {
        webhook: Some(webhook),
        secret,
    })
}

/// Turn a webhook off, or back on within a day.
///
/// # Errors
/// When the caller may not manage webhooks, or there is no such webhook.
pub fn set_hook_off(core: &Core, user: &User, id: i64, off: bool) -> Result<()> {
    check_manages(user)?;
    if core.store.set_hook_deleted(user, id, off.then(now))? {
        return Ok(());
    }
    Err(missing("webhook"))
}

/// The account's last deliveries.
///
/// # Errors
/// When the caller may not manage webhooks, or the database fails.
pub fn list_deliveries(core: &Core, user: &User) -> Result<Vec<Delivery>> {
    check_manages(user)?;
    core.store.deliveries(user)
}

/// Queue a test message.
///
/// # Errors
/// When the caller may not manage webhooks, or there is no such webhook.
pub fn test_hook(core: &Core, user: &User, id: i64) -> Result<()> {
    check_manages(user)?;
    if core.store.queue_test(user, id, now())? {
        return Ok(());
    }
    Err(missing("webhook"))
}

/// Queue a failed delivery again.
///
/// # Errors
/// When the caller may not manage webhooks, or there is no such failed delivery.
pub fn retry_delivery(core: &Core, user: &User, id: i64) -> Result<()> {
    check_manages(user)?;
    if core.store.requeue(user, id, now())? {
        return Ok(());
    }
    Err(missing("message"))
}

/// When to try again after `attempts` failed tries; `None` to give up.
#[must_use]
pub fn next_try(attempts: i32, now: i64) -> Option<i64> {
    let i = usize::try_from(attempts - 1).ok()?;
    WAITS.get(i).map(|w| now + w)
}

/// The body of a delivery.
#[must_use]
pub fn payload(core: &Core, d: &DueDelivery) -> String {
    use kinetio_http::json::{ToJson, to_string};
    #[derive(ToJson)]
    struct Test {
        id: i64,
        event: &'static str,
        created_at: i64,
    }
    #[derive(ToJson)]
    struct Milestone {
        id: i64,
        event: &'static str,
        created_at: i64,
        link: Link,
        clicks: i64,
    }
    #[derive(ToJson)]
    struct Link {
        id: i64,
        code: String,
        short_url: String,
    }
    let (id, created_at) = (d.id, d.reached_at);
    if d.code.is_empty() {
        return to_string(&Test {
            id,
            event: "test",
            created_at,
        });
    }
    to_string(&Milestone {
        id,
        event: "link.milestone",
        created_at,
        link: Link {
            id: d.link_id,
            code: d.code.clone(),
            short_url: core.site.short_url(&d.host, &d.code),
        },
        clicks: d.clicks,
    })
}

/// The `X-Short-Signature` of `body` sent at `now`.
#[must_use]
pub fn sign(secret: &str, now: i64, body: &str) -> String {
    let mut mac = hmac(secret.as_bytes());
    mac.update(format!("{now}.{body}").as_bytes());
    format!("t={now},v1={}", hex(&mac.finalize().into_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_tries() {
        let mut at = 0;
        let mut tries = 1;
        while let Some(next) = next_try(tries, at) {
            assert!(next > at);
            at = next;
            tries += 1;
        }
        assert_eq!(tries, 8);
    }

    #[test]
    fn signature() {
        // printf '1700000000.{}' | openssl dgst -sha256 -hmac whsec_x
        assert_eq!(
            sign("whsec_x", 1_700_000_000, "{}"),
            "t=1700000000,v1=be8cb8325f2202445260a855532f967e30ad2a9394ce28da66ee02880ddcb661"
        );
    }
}
