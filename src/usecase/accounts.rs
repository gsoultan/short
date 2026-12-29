use kakarot::{Code, Error, Result};

use super::{Core, UNDO_SECS, field, missing, password, sha256};
use crate::domain::{
    Account, ApiKey, ChangePassword, CreateApiKey, CreatedApiKey, MAX_PASSWORD, SignIn, SignUp,
    UpdateSettings, User, now, random_base62,
};

/// How long a session lasts without use, in seconds.
pub const SESSION_SECS: i64 = 30 * 24 * 60 * 60;
/// A session is extended at most this often.
const EXTEND_SECS: i64 = 24 * 60 * 60;
const MAX_KEYS: usize = 50;

pub(super) fn start_session(core: &Core, user: i64) -> Result<String> {
    let token = random_base62(43);
    core.store
        .insert_session(&sha256(&token), user, now() + SESSION_SECS)?;
    Ok(token)
}

/// Create an account and sign in; returns the session token too.
///
/// # Errors
/// When the address is taken, or the database fails.
pub fn sign_up(core: &Core, input: &SignUp) -> Result<(Account, String)> {
    let hash = password::hash(&input.password)?;
    let Some(user) = core.store.insert_account(&input.email, &hash, now())? else {
        let m = match core.store.account_by_email(&input.email)? {
            Some(_) => "That email address already has an account. Sign in instead.",
            None => "That email address was removed from this server. Its admin can add it again.",
        };
        return Err(Error::conflict(m).with_field("email", m));
    };
    Ok((get_account(core, &user)?, start_session(core, user.id)?))
}

/// Sign in; returns the session token too.
///
/// # Errors
/// When the address or password is wrong, or the database fails.
pub fn sign_in(core: &Core, input: &SignIn) -> Result<(Account, String)> {
    let row = core.store.account_by_email(input.email.trim())?;
    let ok = input.password.len() <= MAX_PASSWORD
        && password::verify(
            &input.password,
            row.as_ref().map(|r| r.password_hash.as_str()),
        );
    match row {
        // Only to who knows the password.
        Some(r) if ok && r.is_suspended => Err(Error::new(
            Code::FORBIDDEN,
            "This account was suspended. Ask the admin of this server why.",
        )),
        Some(r) if ok => Ok((get_account(core, &r.user)?, start_session(core, r.user.id)?)),
        _ => Err(Error::new(
            Code::UNAUTHORIZED,
            "That email address and password don\u{2019}t match.",
        )),
    }
}

/// Change the password and end every session but the one of `token`.
///
/// # Errors
/// When the current password is wrong, or the database fails.
pub fn change_password(
    core: &Core,
    user: &User,
    token: &str,
    input: &ChangePassword,
) -> Result<()> {
    let row = core.store.account_by_email(&user.email)?;
    let ok = input.current.len() <= MAX_PASSWORD
        && password::verify(
            &input.current,
            row.as_ref().map(|r| r.password_hash.as_str()),
        );
    if !ok {
        return Err(field(
            "current",
            "That isn\u{2019}t your password now. Check it and try again.",
        ));
    }
    let hash = password::hash(&input.password)?;
    core.store
        .set_password(user.id, &hash, Some(&sha256(token)))
}

/// End a session.
///
/// # Errors
/// When the database fails.
pub fn sign_out(core: &Core, token: &str) -> Result<()> {
    core.store.delete_session(&sha256(token))
}

/// Whose session `token` is, keeping it alive while it is used. The
/// second value says that its cookie should be sent again.
///
/// # Errors
/// When the database fails.
pub fn session(core: &Core, token: &str) -> Result<Option<(User, bool)>> {
    let (hash, now) = (sha256(token), now());
    let Some((user, ends)) = core.store.session(&hash, now)? else {
        return Ok(None);
    };
    let extend = ends - now < SESSION_SECS - EXTEND_SECS;
    if extend {
        core.store.extend_session(&hash, now + SESSION_SECS)?;
    }
    Ok(Some((user, extend)))
}

/// The signed-in account.
///
/// # Errors
/// When the database fails.
pub fn get_account(core: &Core, user: &User) -> Result<Account> {
    let mut account = core
        .store
        .account(user.id)?
        .ok_or_else(|| missing("account"))?;
    if account.is_admin {
        account.waiting_reports = core.store.waiting()?;
    }
    Ok(account)
}

/// Change the account's settings.
///
/// # Errors
/// When the database fails.
pub fn update_settings(core: &Core, user: &User, input: &UpdateSettings) -> Result<Account> {
    core.store.set_retention(user.id, input.retention_days)?;
    get_account(core, user)
}

/// The account's API keys.
///
/// # Errors
/// When the database fails.
pub fn list_keys(core: &Core, user: &User) -> Result<Vec<ApiKey>> {
    core.store.keys(user.id)
}

/// Make an API key.
///
/// # Errors
/// When the name is empty or too long, there are too many, or the
/// database fails.
pub fn create_key(core: &Core, user: &User, input: &CreateApiKey) -> Result<CreatedApiKey> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(field(
            "name",
            "Name the key, so you can tell it from the others.",
        ));
    }
    if name.chars().count() > 60 {
        return Err(field("name", "Use at most 60 characters."));
    }
    if core.store.keys(user.id)?.len() >= MAX_KEYS {
        return Err(field("name", "You have 50 keys. Turn one off first."));
    }
    let permissions = super::users::permissions(user, &input.permissions)?;
    let secret = format!("sk_{}", random_base62(32));
    let key = ApiKey {
        name: name.to_owned(),
        prefix: secret.chars().take(7).collect(),
        created_at: now(),
        permissions: permissions.iter().map(|p| p.name().to_owned()).collect(),
        ..ApiKey::default()
    };
    let key = core.store.insert_key(user.id, &key, &sha256(&secret))?;
    Ok(CreatedApiKey {
        key: Some(key),
        secret,
    })
}

/// Turn an API key off, or back on within a day.
///
/// # Errors
/// When there is no such key, or the database fails.
pub fn set_key_revoked(core: &Core, user: &User, id: i64, revoked: bool) -> Result<()> {
    let at = revoked.then(now);
    if core.store.set_key_revoked(user.id, id, at)? {
        return Ok(());
    }
    Err(missing("key"))
}

/// Whose API key `secret` is, with what it is for.
///
/// # Errors
/// When the database fails.
pub fn user_of_key(core: &Core, secret: &str) -> Result<Option<User>> {
    if !secret.starts_with("sk_") {
        return Ok(None);
    }
    core.store.use_key(&sha256(secret), now())
}

/// The time before which something deleted is gone for good.
#[must_use]
pub fn undo_limit(now: i64) -> i64 {
    now - UNDO_SECS
}
