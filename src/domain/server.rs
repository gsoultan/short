use kakarot::middleware::Validate;
use kakarot::{Error, Result};
use kinetio_http::protobuf::Message;

use super::{RETENTION_DAYS, SignUp};

/// Letters and digits that are not mistaken for each other.
const CODE: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A new setup code, like `K7QF-9XWM-2HTR`: 60 random bits.
#[must_use]
pub fn setup_code() -> String {
    use rand::RngExt;
    let mut rng = rand::rng();
    let mut part = || -> String {
        (0..4)
            .map(|_| CODE[rng.random_range(0..CODE.len())] as char)
            .collect()
    };
    [part(), part(), part()].join("-")
}

/// A setup code as it was typed, in the form all ways to type it share.
#[must_use]
pub fn plain_code(typed: &str) -> String {
    typed
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

/// Checks the setup code of a new server.
#[derive(Clone, Default, PartialEq, Message)]
pub struct CheckSetup {
    /// The code from the server's log.
    #[proto(1)]
    pub code: String,
}

impl std::fmt::Debug for CheckSetup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckSetup").finish_non_exhaustive()
    }
}

/// Sets a new server up, all at once: makes the admin's account, signs in
/// and says who else may use the server.
#[derive(Clone, Default, PartialEq, Message)]
pub struct FinishSetup {
    /// The code from the server's log.
    #[proto(1)]
    pub code: String,
    /// The admin's email address.
    #[proto(2)]
    pub email: String,
    /// The admin's password.
    #[proto(3)]
    pub password: String,
    /// How many days of click history the admin keeps: 90, 365 or 730.
    #[proto(4)]
    pub retention_days: i32,
    /// Whether anyone may make an account.
    #[proto(5)]
    pub allow_sign_up: bool,
    /// Whether visitors without an account may shorten links.
    #[proto(6)]
    pub allow_anonymous: bool,
}

impl std::fmt::Debug for FinishSetup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FinishSetup")
            .field("email", &self.email)
            .finish_non_exhaustive()
    }
}

impl Validate for FinishSetup {
    fn validate(&self) -> Result<()> {
        let account = SignUp {
            email: self.email.clone(),
            password: self.password.clone(),
        };
        account.validate()?;
        if RETENTION_DAYS.contains(&self.retention_days) {
            return Ok(());
        }
        Err(Error::invalid(
            "Choose 90 days, 1 year or 2 years.",
            [("retention_days", "must be 90, 365 or 730")],
        ))
    }
}

/// Reads the server's settings. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct GetServer {}

/// Changes who may use the server. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct UpdateServer {
    /// Whether anyone may make an account.
    #[proto(1)]
    pub allow_sign_up: bool,
    /// Whether visitors without an account may shorten links.
    #[proto(2)]
    pub allow_anonymous: bool,
}

/// The server's settings and where it keeps its data.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ServerInfo {
    /// The folder with everything.
    #[proto(1)]
    pub folder: String,
    /// Bytes free on its disk; 0 when not known.
    #[proto(2)]
    pub free_bytes: i64,
    /// Whether anyone may make an account.
    #[proto(3)]
    pub allow_sign_up: bool,
    /// Whether visitors without an account may shorten links.
    #[proto(4)]
    pub allow_anonymous: bool,
    /// Whether `ALLOW_SIGN_UP` decides the first, so it cannot be changed
    /// here.
    #[proto(5)]
    pub sign_up_is_fixed: bool,
    /// Whether `ALLOW_ANONYMOUS` decides the second.
    #[proto(6)]
    pub anonymous_is_fixed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_survive_being_typed() {
        let code = setup_code();
        assert_eq!(code.len(), 14);
        assert_ne!(code, setup_code());
        assert_eq!(plain_code(&code), code.replace('-', ""));
        assert_eq!(
            plain_code(&format!(" {} ", code.to_lowercase())),
            plain_code(&code)
        );
        assert_eq!(plain_code("oil0-11"), "011011");
    }
}
