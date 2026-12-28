//! Setting a new server up, and the settings of the server itself.

use std::sync::{PoisonError, RwLock};

use kakarot::{Code, Error, Result};

use super::ports::Store;
use super::{Core, field, get_account, password, sha256, start_session};
use crate::domain::{
    Account, FinishSetup, ServerInfo, UpdateServer, User, now, plain_code, setup_code,
};

/// Who may use the server without being invited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Whether anyone may make an account.
    pub sign_up: bool,
    /// Whether visitors without an account may shorten links.
    pub anonymous: bool,
}

/// What the environment says about [`Rules`], which nothing in the app
/// can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fixed {
    /// `ALLOW_SIGN_UP`.
    pub sign_up: Option<bool>,
    /// `ALLOW_ANONYMOUS`.
    pub anonymous: Option<bool>,
}

struct State {
    /// The code that sets the server up, until it is.
    setup: Option<String>,
    stored: Rules,
}

/// Who may use the server now.
pub struct Access {
    fixed: Fixed,
    state: RwLock<State>,
}

impl Access {
    /// Read the settings. A server without accounts is new: it gets a
    /// setup code.
    ///
    /// # Errors
    /// When the database fails.
    pub fn open(store: &dyn Store, fixed: Fixed) -> Result<Access> {
        Ok(Access {
            fixed,
            state: RwLock::new(State {
                setup: (!store.has_accounts()?).then(setup_code),
                // Servers from before these were settings were open.
                stored: store.rules()?.unwrap_or(Rules {
                    sign_up: true,
                    anonymous: true,
                }),
            }),
        })
    }

    fn state(&self) -> std::sync::RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The code that sets this server up; `None` once it is.
    #[must_use]
    pub fn setup_code(&self) -> Option<String> {
        self.state().setup.clone()
    }

    /// Whether the server is new.
    #[must_use]
    pub fn needs_setup(&self) -> bool {
        self.state().setup.is_some()
    }

    /// The rules in force. A new server is closed, so that nobody comes
    /// before its owner.
    #[must_use]
    pub fn rules(&self) -> Rules {
        let s = self.state();
        let is_new = s.setup.is_some();
        Rules {
            sign_up: !is_new && self.fixed.sign_up.unwrap_or(s.stored.sign_up),
            anonymous: self
                .fixed
                .anonymous
                .unwrap_or(!is_new && s.stored.anonymous),
        }
    }

    /// Change the rules with `save`, which stores them.
    fn change<T>(&self, rules: Rules, save: impl FnOnce() -> Result<T>) -> Result<T> {
        // Held while saving, so that two changes cannot be stored in one
        // order and take effect in the other.
        let mut s = self.state.write().unwrap_or_else(PoisonError::into_inner);
        let done = save()?;
        s.stored = rules;
        s.setup = None;
        Ok(done)
    }
}

fn already() -> Error {
    Error::new(
        Code::CONFLICT,
        "This server is already set up. Sign in instead.",
    )
}

/// Refuse anyone who has not seen the server's log.
fn check_code(core: &Core, typed: &str) -> Result<()> {
    let code = core.access.setup_code().ok_or_else(already)?;
    // Hashes, so that the time this takes tells nothing of the code.
    if sha256(&plain_code(&code)) == sha256(&plain_code(typed)) {
        return Ok(());
    }
    Err(field(
        "code",
        "That isn\u{2019}t the code. The newest one in the log is right.",
    ))
}

fn info(core: &Core, rules: Rules) -> ServerInfo {
    let fixed = core.access.fixed;
    ServerInfo {
        folder: core.disk.folder(),
        free_bytes: core.disk.free().unwrap_or(0),
        allow_sign_up: rules.sign_up,
        allow_anonymous: rules.anonymous,
        sign_up_is_fixed: fixed.sign_up.is_some(),
        anonymous_is_fixed: fixed.anonymous.is_some(),
    }
}

/// Check the code of a new server; returns what setting it up starts
/// from.
///
/// # Errors
/// When the code is wrong or the server is set up.
pub fn check_setup(core: &Core, code: &str) -> Result<ServerInfo> {
    check_code(core, code)?;
    let fixed = core.access.fixed;
    Ok(info(
        core,
        Rules {
            sign_up: fixed.sign_up.unwrap_or(false),
            anonymous: fixed.anonymous.unwrap_or(false),
        },
    ))
}

/// Set a new server up and sign its admin in; returns the session token
/// too.
///
/// # Errors
/// When the code is wrong, the server is set up, or the database fails.
pub fn finish_setup(core: &Core, input: &FinishSetup) -> Result<(Account, String)> {
    check_code(core, &input.code)?;
    let hash = password::hash(&input.password)?;
    let rules = Rules {
        sign_up: input.allow_sign_up,
        anonymous: input.allow_anonymous,
    };
    let user = core.access.change(rules, || {
        core.store
            .insert_admin(&input.email, &hash, input.retention_days, rules, now())?
            .ok_or_else(already)
    })?;
    Ok((get_account(core, &user)?, start_session(core, user.id)?))
}

pub(super) fn check_admin(core: &Core, user: &User) -> Result<()> {
    if get_account(core, user)?.is_admin {
        return Ok(());
    }
    Err(Error::new(
        Code::FORBIDDEN,
        "Only the admin of this server can do that.",
    ))
}

/// The server's settings.
///
/// # Errors
/// When the caller is no admin, or the database fails.
pub fn get_server(core: &Core, user: &User) -> Result<ServerInfo> {
    check_admin(core, user)?;
    Ok(info(core, core.access.rules()))
}

/// Change who may use the server.
///
/// # Errors
/// When the caller is no admin, or the database fails.
pub fn update_server(core: &Core, user: &User, input: &UpdateServer) -> Result<ServerInfo> {
    check_admin(core, user)?;
    // What the environment decides keeps its own setting beneath, for
    // when the variable is gone.
    let (fixed, stored) = (core.access.fixed, core.access.state().stored);
    let rules = Rules {
        sign_up: match fixed.sign_up {
            Some(_) => stored.sign_up,
            None => input.allow_sign_up,
        },
        anonymous: match fixed.anonymous {
            Some(_) => stored.anonymous,
            None => input.allow_anonymous,
        },
    };
    core.access.change(rules, || core.store.set_rules(rules))?;
    Ok(info(core, core.access.rules()))
}
