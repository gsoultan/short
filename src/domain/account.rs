use kakarot::middleware::Validate;
use kakarot::{Error, Result};
use kinetio_http::json::{FromJson, ToJson};
use kinetio_http::protobuf::Message;

/// How long click history may be kept, in days.
pub const RETENTION_DAYS: [i32; 3] = [90, 365, 730];

/// The shortest password an account may have.
pub const MIN_PASSWORD: usize = 10;
/// The longest password anything hashes, so hashing stays cheap.
pub const MAX_PASSWORD: usize = 256;

/// The signed-in account.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Account {
    /// Its email address.
    #[proto(1)]
    pub email: String,
    /// How many days of click history it keeps.
    #[proto(2)]
    pub retention_days: i32,
    /// Whether it may change the server's settings.
    #[proto(3)]
    pub is_admin: bool,
    /// How many reported links wait for an admin; 0 for anyone else.
    #[proto(4)]
    pub waiting_reports: i64,
    /// `administrator`, `operator`, `viewer`, or `member` for someone with
    /// only their own links.
    #[proto(5)]
    pub role: String,
}

/// Creates an account and signs in.
#[derive(Clone, Default, PartialEq, Message)]
pub struct SignUp {
    /// The email address.
    #[proto(1)]
    pub email: String,
    /// The password.
    #[proto(2)]
    pub password: String,
}

/// Signs in.
#[derive(Clone, Default, PartialEq, Message)]
pub struct SignIn {
    /// The email address.
    #[proto(1)]
    pub email: String,
    /// The password.
    #[proto(2)]
    pub password: String,
}

macro_rules! hide_password {
    ($($ty:ident),*) => {$(
        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($ty)).field("email", &self.email).finish_non_exhaustive()
            }
        }
    )*};
}
hide_password!(SignUp, SignIn);

/// Changes the account's password. Every other session ends; API keys
/// keep working.
#[derive(Clone, Default, PartialEq, Message)]
pub struct ChangePassword {
    /// The password now.
    #[proto(1)]
    pub current: String,
    /// The new password.
    #[proto(2)]
    pub password: String,
}

impl std::fmt::Debug for ChangePassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChangePassword").finish_non_exhaustive()
    }
}

/// What is wrong with a new password.
fn password_problem(password: &str) -> Option<&'static str> {
    if password.chars().count() < MIN_PASSWORD {
        Some("Use at least 10 characters.")
    } else if password.len() > MAX_PASSWORD {
        Some("Use at most 256 characters.")
    } else {
        None
    }
}

impl Validate for ChangePassword {
    fn validate(&self) -> Result<()> {
        match password_problem(&self.password) {
            Some(p) => Err(Error::invalid(p, [("password", p)])),
            None => Ok(()),
        }
    }
}

fn email_ok(s: &str) -> bool {
    let Some((name, host)) = s.split_once('@') else {
        return false;
    };
    s.len() <= 254
        && !name.is_empty()
        && !host.contains('@')
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// What is wrong with an email address.
pub(super) fn email_problem(email: &str) -> Option<&'static str> {
    (!email_ok(email)).then_some("Enter an email address, like you@example.com.")
}

impl Validate for SignUp {
    fn validate(&self) -> Result<()> {
        let mut fields = Vec::new();
        if let Some(p) = email_problem(&self.email) {
            fields.push(("email", p));
        }
        if let Some(p) = password_problem(&self.password) {
            fields.push(("password", p));
        }
        if fields.is_empty() {
            Ok(())
        } else {
            Err(Error::invalid(
                "Check your email address and password.",
                fields,
            ))
        }
    }
}

/// Signs out.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct SignOut {}

/// The answer to an operation with nothing to report.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, kakarot::Schema, Message)]
pub struct Done {}

/// Reads the signed-in account.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct GetAccount {}

/// Changes the account's settings.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct UpdateSettings {
    /// How many days of click history to keep: 90, 365 or 730.
    #[proto(1)]
    pub retention_days: i32,
}

impl Validate for UpdateSettings {
    fn validate(&self) -> Result<()> {
        if RETENTION_DAYS.contains(&self.retention_days) {
            return Ok(());
        }
        Err(Error::invalid(
            "Choose 90 days, 1 year or 2 years.",
            [("retention_days", "must be 90, 365 or 730")],
        ))
    }
}

/// An API key, without its secret.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ApiKey {
    /// Its id.
    #[proto(1)]
    pub id: i64,
    /// What uses it.
    #[proto(2)]
    pub name: String,
    /// The first characters of the secret, to recognise it by.
    #[proto(3)]
    pub prefix: String,
    /// When it was last used, or 0.
    #[proto(4)]
    pub last_used_at: i64,
    /// When it was made.
    #[proto(5)]
    pub created_at: i64,
    /// What it is for: `links`, `users` or `metrics`.
    #[proto(6)]
    pub permissions: Vec<String>,
}

/// Lists the account's API keys.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ListApiKeys {}

/// The account's API keys, newest first.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ApiKeys {
    /// The keys.
    #[proto(1)]
    pub keys: Vec<ApiKey>,
}

/// Makes an API key.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct CreateApiKey {
    /// What will use it.
    #[proto(1)]
    pub name: String,
    /// What it is for: `links`, or for an administrator also `users` and
    /// `metrics`. Empty for only `links`.
    #[proto(2)]
    pub permissions: Vec<String>,
}

/// A new key with its secret, which is never shown again.
#[derive(Clone, Default, PartialEq, Message)]
pub struct CreatedApiKey {
    /// The key.
    #[proto(1)]
    pub key: Option<ApiKey>,
    /// The secret.
    #[proto(2)]
    pub secret: String,
}

impl std::fmt::Debug for CreatedApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedApiKey")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// Turns an API key off.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct RevokeApiKey {
    /// Which.
    #[proto(1)]
    pub id: i64,
}

/// Turns an API key back on, within a day of turning it off.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct RestoreApiKey {
    /// Which.
    #[proto(1)]
    pub id: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_up_checks_both_fields() {
        let bad = SignUp {
            email: "nobody".into(),
            password: "short".into(),
        };
        let e = bad.validate().unwrap_err();
        assert!(e.fields.contains_key("email") && e.fields.contains_key("password"));
        let ok = SignUp {
            email: "ann@example.com".into(),
            password: "correct horse".into(),
        };
        assert!(ok.validate().is_ok());
        assert!(!format!("{ok:?}").contains("horse"));
        for bad in [
            "a@b",
            "@example.com",
            "a b@example.com",
            "a@@example.com",
            "a@example.com.",
        ] {
            assert!(!email_ok(bad), "{bad}");
        }
    }
}
