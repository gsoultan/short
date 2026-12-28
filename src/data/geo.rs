//! Countries from a GeoIP database file, such as `GeoLite2-Country.mmdb`.

use std::net::IpAddr;
use std::path::Path;

use kakarot::{Error, Result};
use maxminddb::{Reader, path};

/// Finds the country of an address, when there is a database.
#[derive(Default)]
pub struct Geo(Option<Reader<Vec<u8>>>);

impl Geo {
    /// Read the database at `path`; without one no country is known.
    ///
    /// # Errors
    /// When the file is missing or damaged.
    pub fn open(path: Option<&Path>) -> Result<Geo> {
        let Some(path) = path else {
            return Ok(Geo(None));
        };
        let reader = Reader::open_readfile(path)
            .map_err(|e| Error::internal_msg(format!("read {}: {e}", path.display())))?;
        Ok(Geo(Some(reader)))
    }

    /// Whether there is a database.
    #[must_use]
    pub fn is_known(&self) -> bool {
        self.0.is_some()
    }

    /// The ISO code of the country `ip` is in; empty when not known.
    #[must_use]
    pub fn country(&self, ip: IpAddr) -> String {
        let found = self.0.as_ref().and_then(|r| {
            r.lookup(ip)
                .ok()?
                .decode_path::<String>(&path!["country", "iso_code"])
                .ok()?
        });
        found.unwrap_or_default()
    }
}
