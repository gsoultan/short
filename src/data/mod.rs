//! The outside: SQLite, TalusDB, blocklists, DNS and GeoIP, behind the
//! ports the usecases declare.

pub mod clicks;
pub mod dns;
pub mod geo;
pub mod guard;
pub mod routes;
pub mod safety;
pub mod store;

use std::path::Path;

/// Create a folder, with its parents, that only this user can open: the
/// data holds password hashes and signing keys. One that is there stays
/// as it is.
///
/// # Errors
/// When it cannot be created.
pub fn private_folder(path: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.recursive(true).create(path)
}

/// Create a file, if it is missing, and let only this user read it.
fn private_file(path: &Path) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let file = o.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // One from an older version may be open to all. Another user's
        // file cannot be changed, and is theirs to protect.
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    drop(file);
    Ok(())
}
