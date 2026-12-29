//! Keeping the server up to date.

use kakarot::{Code, Error, Result};

use super::{Core, check_admin};
use crate::domain::{User, VersionInfo};

fn info(core: &Core) -> Result<VersionInfo> {
    Ok(VersionInfo {
        auto_update: core.store.auto_update()?,
        ..core.releases.known()
    })
}

/// Which version runs, and whether there is a newer one.
///
/// # Errors
/// When the caller is no admin, or the database fails.
pub fn get_version(core: &Core, user: &User) -> Result<VersionInfo> {
    check_admin(core, user)?;
    info(core)
}

/// Look for a newer version now.
///
/// # Errors
/// When the caller is no admin, or the database fails.
pub fn check_version(core: &Core, user: &User) -> Result<VersionInfo> {
    check_admin(core, user)?;
    core.releases.check();
    info(core)
}

/// Have the newest version installed.
///
/// # Errors
/// When the caller is no admin, there is no newer version, or this server
/// cannot install one.
pub fn install_version(core: &Core, user: &User) -> Result<VersionInfo> {
    check_admin(core, user)?;
    let known = core.releases.known();
    let refuse = |m: &str| Err(Error::new(Code::CONFLICT, m));
    if !known.can_install {
        return refuse("This server can\u{2019}t update itself. Install the new version by hand.");
    }
    if !known.is_newer {
        return refuse("This is the newest version already.");
    }
    if !known.installing {
        core.releases.install()?;
    }
    info(core)
}

/// Choose whether new versions are installed without asking. One that is
/// known already is installed at once.
///
/// # Errors
/// When the caller is no admin, or the database fails.
pub fn set_auto_update(core: &Core, user: &User, on: bool) -> Result<VersionInfo> {
    check_admin(core, user)?;
    core.store.set_auto_update(on)?;
    install_if_wanted(core)?;
    info(core)
}

/// Look for a newer version, and have it installed if the admin wants
/// that.
///
/// # Errors
/// When the database fails, or the updater cannot be asked.
pub fn follow_releases(core: &Core) -> Result<()> {
    core.releases.check();
    install_if_wanted(core)
}

fn install_if_wanted(core: &Core) -> Result<()> {
    let v = info(core)?;
    if v.auto_update && v.is_newer && v.can_install && !v.installing {
        eprintln!("short: updating from {} to {}", v.version, v.newest);
        core.releases.install()?;
    }
    Ok(())
}
