//! Password hashing, with Argon2id. It is slow on purpose, so callers
//! limit how many run at once.

use std::sync::OnceLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use kakarot::{Error, Result};

/// Hash a password for storage.
///
/// # Errors
/// When the system has no randomness for the salt.
pub fn hash(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| Error::internal_msg(format!("hash a password: {e}")))
}

/// Whether `password` is the one `stored` was made from. With no stored
/// hash it takes as long as with one and answers no, so the time does not
/// tell whether an account exists.
#[must_use]
pub fn verify(password: &str, stored: Option<&str>) -> bool {
    static DUMMY: OnceLock<String> = OnceLock::new();
    let against = stored.unwrap_or_else(|| DUMMY.get_or_init(|| hash("dummy").unwrap_or_default()));
    let matches = PasswordHash::new(against).is_ok_and(|h| {
        Argon2::default()
            .verify_password(password.as_bytes(), &h)
            .is_ok()
    });
    matches && stored.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_verify() {
        let h = hash("correct horse").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify("correct horse", Some(&h)));
        assert!(!verify("wrong", Some(&h)));
        assert!(!verify("dummy", None));
        assert!(!verify("", Some("not a hash")));
    }
}
