//! `short update`: replaces the installed package with the newest release.
//!
//! It runs as root, from a terminal or as `short-update.service`, which
//! systemd starts when the server asks for it. It takes nothing from the
//! server but that wish: which release is the newest, and whether a
//! download is genuine, it finds out for itself. So the most a server that
//! was broken into can do is have the newest release installed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use kakarot::{Error, Result};

use crate::VERSION;
use crate::config::Config;
use crate::data::private_folder;
use crate::data::releases::{Release, client, why};
use crate::domain::Version;

/// Only root can write above it, so nobody can swap a package between the
/// check and the installation.
const FOLDER: &str = "/var/cache/short-update";

fn problem(text: impl Into<String>) -> Error {
    Error::internal_msg(text)
}

/// What installed the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Packager {
    Deb,
    Rpm,
}

impl Packager {
    /// The one that has `program`.
    fn of(program: &Path) -> Option<Packager> {
        let has = |name: &str, flag: &str| {
            Command::new(name)
                .arg(flag)
                .arg(program)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        if has("dpkg-query", "-S") {
            Some(Packager::Deb)
        } else if has("rpm", "-qf") {
            Some(Packager::Rpm)
        } else {
            None
        }
    }

    /// The name of a release's package for a machine like `arch`.
    fn file(self, version: Version, arch: &str) -> Option<String> {
        Some(match (self, arch) {
            (Packager::Deb, "x86_64") => format!("short_{version}_amd64.deb"),
            (Packager::Deb, "aarch64") => format!("short_{version}_arm64.deb"),
            (Packager::Rpm, "x86_64" | "aarch64") => format!("short-{version}-1.{arch}.rpm"),
            _ => return None,
        })
    }

    /// What installs `package`. Neither asks anything, takes an older
    /// version, or changes the configuration.
    fn install(self, package: &Path) -> Command {
        let mut c;
        match self {
            // Not dpkg, which would leave the package half installed when
            // it needs something new, and does not know of `apt-mark hold`.
            Packager::Deb => {
                c = Command::new("apt-get");
                c.args(["install", "--yes", "--no-remove", "--no-install-recommends"])
                    .args(["-o", "DPkg::Lock::Timeout=300"])
                    .args(["-o", "Dpkg::Options::=--force-confdef"])
                    .args(["-o", "Dpkg::Options::=--force-confold"])
                    .env("DEBIAN_FRONTEND", "noninteractive")
                    // It would restart services that have nothing to do
                    // with this.
                    .env("NEEDRESTART_SUSPEND", "1");
            }
            Packager::Rpm => {
                c = Command::new("rpm");
                c.arg("-U");
            }
        }
        c.arg(package).stdin(Stdio::null());
        c
    }
}

fn api(config: &Config) -> Result<&str> {
    let api = config.releases.as_deref();
    api.ok_or_else(|| problem("UPDATE_URL is 0, so new releases are not looked for"))
}

/// Say whether there is a newer release.
///
/// # Errors
/// When the releases cannot be read.
pub fn check(config: &Config) -> Result<()> {
    let newest = Release::newest(&client(), api(config)?)?;
    match Version::parse(VERSION) {
        Some(mine) if newest.version <= mine => println!("short {VERSION} is the newest version."),
        Some(_) => println!(
            "short {} is out, and this is {VERSION}. {}",
            newest.version, newest.page
        ),
        None => println!(
            "This short was built from source. The newest release is {}.",
            newest.version
        ),
    }
    Ok(())
}

fn update(config: &Config) -> Result<()> {
    if !rustix::process::geteuid().is_root() {
        return Err(problem("only root can install packages: sudo short update"));
    }
    let program =
        std::env::current_exe().map_err(|e| problem(format!("find this program: {e}")))?;
    let by_hand =
        "this short is not from the deb or rpm package, so update it the way it was installed";
    let mine = Version::parse(VERSION).ok_or_else(|| problem(by_hand))?;
    let packager = Packager::of(&program).ok_or_else(|| problem(by_hand))?;

    let (agent, api) = (client(), api(config)?);
    let newest = Release::newest(&agent, api)?;
    if newest.version <= mine {
        return Err(problem(format!("short {VERSION} is the newest version")));
    }
    let name = packager
        .file(newest.version, std::env::consts::ARCH)
        .ok_or_else(|| problem("there are no packages for this kind of machine"))?;
    println!("Getting {name}");
    let package = newest.download(&agent, api, &name)?;
    println!("It is genuine. Installing it");

    let folder = Path::new(FOLDER);
    let file = folder.join(&name);
    private_folder(folder)
        .and_then(|()| std::fs::write(&file, &package))
        .map_err(|e| problem(format!("write {}: {e}", file.display())))?;
    let done = packager.install(&file).status();
    // Whatever became of it, the file has done its work.
    let _ = std::fs::remove_dir_all(folder);
    match done {
        Ok(s) if s.success() => {
            println!("Updated short from {VERSION} to {}.", newest.version);
            Ok(())
        }
        Ok(_) => Err(problem(format!(
            "the system could not install {name}. Its log is in: journalctl -u short-update"
        ))),
        Err(e) => Err(problem(format!("start the installation of {name}: {e}"))),
    }
}

/// Install the newest release.
///
/// # Errors
/// When there is none, it is not genuine, or it cannot be installed. As a
/// service, the server is told why.
pub fn run(config: &Config) -> Result<()> {
    let said: Option<&PathBuf> = config.update_problem.as_ref();
    if let Some(path) = said {
        let _ = std::fs::remove_file(path);
    }
    let done = update(config);
    if let (Some(path), Err(e)) = (said, &done)
        && let Err(e) = std::fs::write(path, format!("{}\n", why(e)))
    {
        eprintln!("write {}: {e}", path.display());
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_have_the_names_that_releases_give_them() {
        let v = Version::parse("1.1.0").unwrap();
        let name = |p: Packager, arch| p.file(v, arch).unwrap_or_default();
        assert_eq!(name(Packager::Deb, "x86_64"), "short_1.1.0_amd64.deb");
        assert_eq!(name(Packager::Deb, "aarch64"), "short_1.1.0_arm64.deb");
        assert_eq!(name(Packager::Rpm, "x86_64"), "short-1.1.0-1.x86_64.rpm");
        assert_eq!(name(Packager::Rpm, "aarch64"), "short-1.1.0-1.aarch64.rpm");
        assert_eq!(name(Packager::Deb, "riscv64"), "");
    }
}
