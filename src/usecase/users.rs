//! The people who may use the server, and what each may do.

use kakarot::{Code, Error, Result};

use super::ports::UserFilter;
use super::{Core, check_admin, field, missing, password, undo_limit};
use crate::domain::{
    AddUser, AddedUser, ListUsers, NewPassword, Permission, Role, UpdateUser, User, UserInfo,
    UserPage, now, random_base62,
};

/// Characters in a password the server makes: 95 random bits.
const PASSWORD_LEN: usize = 16;

fn forbidden(m: &str) -> Error {
    Error::new(Code::FORBIDDEN, m)
}

/// Refuse a viewer.
pub(super) fn check_edits(user: &User) -> Result<()> {
    if user.role.edits_links() {
        return Ok(());
    }
    Err(forbidden(
        "You can see links, but not change them. An administrator can give you another role.",
    ))
}

/// Refuse those who only use the team's domains and webhooks.
pub(super) fn check_manages(user: &User) -> Result<()> {
    if user.role.manages() {
        return Ok(());
    }
    Err(forbidden("Only an administrator can change that."))
}

/// Refuse a key that would touch an administrator: a leaked one must not
/// be able to take the server over.
fn check_key(user: &User, role: Role) -> Result<()> {
    if user.key.is_none() || role != Role::Administrator {
        return Ok(());
    }
    Err(forbidden(
        "An API key can\u{2019}t add or change administrators. Do it in the app.",
    ))
}

fn role_of(u: &UserInfo) -> Role {
    Role::named(&u.role).unwrap_or_default()
}

/// Someone the caller may change: not themselves, so that there is always
/// an administrator.
fn other(core: &Core, user: &User, id: i64, about_self: &str) -> Result<UserInfo> {
    check_admin(user)?;
    if id == user.id {
        return Err(Error::conflict(about_self));
    }
    let found = core.store.user(id)?.ok_or_else(|| missing("user"))?;
    check_key(user, role_of(&found))?;
    Ok(found)
}

/// List the server's users.
///
/// # Errors
/// When the caller is no administrator, the cursor is not one this
/// returned, or the database fails.
pub fn list_users(core: &Core, user: &User, input: &ListUsers) -> Result<UserPage> {
    check_admin(user)?;
    let limit = match input.limit {
        0 => 50,
        n => usize::try_from(n).unwrap_or(50),
    };
    let after = if input.cursor.is_empty() {
        None
    } else {
        let parts = input.cursor.split_once('.');
        let ids = parts.and_then(|(role, id)| Some((role.parse().ok()?, id.parse().ok()?)));
        Some(ids.ok_or_else(|| field("cursor", "is not a cursor"))?)
    };
    let mut users = core.store.users(&UserFilter {
        query: input.query.trim().to_owned(),
        after,
        limit: limit + 1,
    })?;
    let more = users.len() > limit;
    users.truncate(limit);
    let next = match users.last() {
        Some(last) if more => {
            let role = role_of(last);
            let place = Role::ALL.iter().position(|r| *r == role).unwrap_or(0);
            format!("{place}.{}", last.id)
        }
        _ => String::new(),
    };
    Ok(UserPage { users, next })
}

/// Add someone. An address that was removed gets its account back, with
/// the new role and password.
///
/// # Errors
/// When the caller is no administrator, the address has an account, or
/// the database fails.
pub fn add_user(core: &Core, user: &User, input: &AddUser) -> Result<AddedUser> {
    check_admin(user)?;
    let role = Role::named(&input.role).unwrap_or_default();
    check_key(user, role)?;
    let password = random_base62(PASSWORD_LEN);
    let hash = password::hash(&password)?;
    let made = core
        .store
        .add_user(input.email.trim(), role, &hash, now())?
        .ok_or_else(|| {
            let m = "That email address already has an account here.";
            Error::conflict(m).with_field("email", m)
        })?;
    Ok(AddedUser {
        user: Some(made),
        password,
    })
}

/// Change what someone may do.
///
/// # Errors
/// When the caller is no administrator or means themselves, there is no
/// such user, or the database fails.
pub fn update_user(core: &Core, user: &User, input: &UpdateUser) -> Result<UserInfo> {
    let found = other(
        core,
        user,
        input.id,
        "You can\u{2019}t change your own role. Another administrator can.",
    )?;
    let role = Role::named(&input.role).unwrap_or_default();
    check_key(user, role)?;
    if found.suspended {
        return Err(Error::conflict(
            "This account is suspended. Lift the suspension first.",
        ));
    }
    if !core.store.set_role(user.id, input.id, role)? {
        return Err(missing("user"));
    }
    core.store.user(input.id)?.ok_or_else(|| missing("user"))
}

/// Remove someone from the team, which keeps their links.
///
/// # Errors
/// When the caller is no administrator or means themselves, there is no
/// such user, they are a member, or the database fails.
pub fn remove_user(core: &Core, user: &User, id: i64) -> Result<()> {
    let found = other(core, user, id, "You can\u{2019}t remove yourself.")?;
    // Nobody would see their links, and they would go on working.
    if role_of(&found) == Role::Member {
        return Err(Error::conflict(
            "A member\u{2019}s links are their own. Suspend them, which blocks the links too, or give them another role first.",
        ));
    }
    if core.store.remove_user(user.id, id, now())? {
        return Ok(());
    }
    Err(missing("user"))
}

/// Bring back someone removed less than a day ago.
///
/// # Errors
/// When the caller is no administrator, there is no such user, or the
/// database fails.
pub fn restore_user(core: &Core, user: &User, id: i64) -> Result<()> {
    check_admin(user)?;
    let role = core.store.restorable(id, undo_limit(now()))?;
    check_key(user, role.ok_or_else(|| missing("user"))?)?;
    core.store.restore_user(id)
}

/// Give someone a new password and end their sessions; returns their
/// address too.
///
/// # Errors
/// When the caller is no administrator or means themselves, there is no
/// such user, or the database fails.
pub fn reset_password(core: &Core, user: &User, id: i64) -> Result<(String, NewPassword)> {
    let found = other(core, user, id, "Change your own password under Settings.")?;
    let password = random_base62(PASSWORD_LEN);
    let hash = password::hash(&password)?;
    core.store.set_password(id, &hash, None)?;
    Ok((found.email, NewPassword { password }))
}

/// Check what a new key is to be for. Only administrators have more to
/// give away than links.
pub(super) fn permissions(user: &User, names: &[String]) -> Result<Vec<Permission>> {
    if names.is_empty() {
        return Ok(vec![Permission::Links]);
    }
    let asked: Option<Vec<Permission>> = names.iter().map(|n| Permission::named(n)).collect();
    let asked =
        asked.ok_or_else(|| field("permissions", "Choose from links, users and metrics."))?;
    if asked.iter().any(|p| *p != Permission::Links) {
        check_admin(user)?;
    }
    let all = Permission::ALL.into_iter();
    Ok(all.filter(|p| asked.contains(p)).collect())
}
