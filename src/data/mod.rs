//! The outside: SQLite, TalusDB, blocklists, DNS and GeoIP, behind the
//! ports the usecases declare.

pub mod clicks;
pub mod dns;
pub mod geo;
pub mod guard;
pub mod machine;
pub mod releases;
pub mod routes;
pub mod safety;
pub mod store;

use std::path::{Path, PathBuf};

use crate::usecase::ports::{Disk, Space};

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

/// The folder with the server's data.
pub struct DataFolder(pub PathBuf);

impl Disk for DataFolder {
    fn folder(&self) -> String {
        let whole = std::path::absolute(&self.0);
        whole.as_ref().unwrap_or(&self.0).display().to_string()
    }

    fn space(&self) -> Option<Space> {
        let disk = rustix::fs::statvfs(&self.0).ok()?;
        let bytes = |blocks: u64| i64::try_from(blocks.saturating_mul(disk.f_frsize)).ok();
        Some(Space {
            free: bytes(disk.f_bavail)?,
            total: bytes(disk.f_blocks)?,
        })
    }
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
