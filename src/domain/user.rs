use kakarot::middleware::Validate;
use kakarot::{Error, HttpRequest, Result, Schema};
use kinetio_http::json::{FromJson, ToJson};
use kinetio_http::protobuf::Message;

use super::email_problem;

/// What an account may do. All but members are the server's team, which
/// shares its links, domains and webhooks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// Manages the server, its users and its safety, and all below.
    Administrator,
    /// Makes, changes and deletes the team's links.
    Operator,
    /// Sees the team's links and their clicks.
    Viewer,
    /// Has links, domains and webhooks of their own, which only they see.
    #[default]
    Member,
}

impl Role {
    /// Every role, in the order users are listed.
    pub const ALL: [Role; 4] = [
        Role::Administrator,
        Role::Operator,
        Role::Viewer,
        Role::Member,
    ];

    /// Its name in the API and the database.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Role::Administrator => "administrator",
            Role::Operator => "operator",
            Role::Viewer => "viewer",
            Role::Member => "member",
        }
    }

    /// The role with a name.
    #[must_use]
    pub fn named(name: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.name() == name)
    }

    /// Whether it shares the team's links.
    #[must_use]
    pub fn in_team(self) -> bool {
        self != Role::Member
    }

    /// Whether it may make, change and delete links.
    #[must_use]
    pub fn edits_links(self) -> bool {
        self != Role::Viewer
    }

    /// Whether it may change the domains and webhooks it sees.
    #[must_use]
    pub fn manages(self) -> bool {
        matches!(self, Role::Administrator | Role::Member)
    }
}

/// What an API key may be used for, within what its account may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Links and their clicks.
    Links,
    /// The server's users, but not its administrators.
    Users,
    /// The server's resource metrics.
    Metrics,
}

impl Permission {
    /// Every permission.
    pub const ALL: [Permission; 3] = [Permission::Links, Permission::Users, Permission::Metrics];

    /// Its name in the API and the database.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Permission::Links => "links",
            Permission::Users => "users",
            Permission::Metrics => "metrics",
        }
    }

    /// The permission with a name.
    #[must_use]
    pub fn named(name: &str) -> Option<Permission> {
        Permission::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// The authenticated caller, carried in the context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct User {
    /// The account's id.
    pub id: i64,
    /// Its email address.
    pub email: String,
    /// What it may do.
    pub role: Role,
    /// What the API key it used is for; `None` for a person who signed in.
    pub key: Option<Vec<Permission>>,
}

/// Someone who may use the server.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct UserInfo {
    /// The account's id.
    #[proto(1)]
    pub id: i64,
    /// Its email address.
    #[proto(2)]
    pub email: String,
    /// `administrator`, `operator`, `viewer`, or `member` for someone with
    /// only their own links.
    #[proto(3)]
    pub role: String,
    /// How many links they made.
    #[proto(4)]
    pub links: i64,
    /// When they were added or signed up (Unix seconds).
    #[proto(5)]
    pub created_at: i64,
    /// Whether they are suspended, with all links they made.
    #[proto(6)]
    pub suspended: bool,
}

/// Lists the server's users: administrators, operators, viewers, then
/// members. Only for administrators.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct ListUsers {
    /// Only users whose email address contains this.
    #[proto(1)]
    #[http(query = "query")]
    pub query: String,
    /// The `next` of the page before.
    #[proto(2)]
    #[http(query = "cursor")]
    pub cursor: String,
    /// How many, up to 200; 0 for 50.
    #[proto(3)]
    #[http(query = "limit")]
    pub limit: i32,
}

impl Validate for ListUsers {
    fn validate(&self) -> Result<()> {
        if (0..=200).contains(&self.limit) {
            return Ok(());
        }
        let m = "must be 1 to 200";
        Err(Error::invalid("invalid list request", [("limit", m)]))
    }
}

/// A page of users.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct UserPage {
    /// The users.
    #[proto(1)]
    pub users: Vec<UserInfo>,
    /// The cursor of the next page; empty on the last.
    #[proto(2)]
    pub next: String,
}

fn role_problem(role: &str) -> Option<(&'static str, &'static str)> {
    let m = "Choose administrator, operator, viewer or member.";
    Role::named(role).is_none().then_some(("role", m))
}

/// Adds someone, with a password the server makes. Only for
/// administrators.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, FromJson, Schema, Message)]
pub struct AddUser {
    /// Their email address.
    #[proto(1)]
    pub email: String,
    /// `administrator`, `operator`, `viewer` or `member`.
    #[proto(2)]
    pub role: String,
}

impl Validate for AddUser {
    fn validate(&self) -> Result<()> {
        let email = email_problem(self.email.trim()).map(|p| ("email", p));
        let fields: Vec<_> = email.into_iter().chain(role_problem(&self.role)).collect();
        match fields.first() {
            Some((_, m)) => Err(Error::invalid(*m, fields)),
            None => Ok(()),
        }
    }
}

/// Someone who was added, with their first password, which is never shown
/// again.
#[derive(Clone, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct AddedUser {
    /// Who.
    #[proto(1)]
    pub user: Option<UserInfo>,
    /// Their password. They can change it under Settings.
    #[proto(2)]
    pub password: String,
}

impl std::fmt::Debug for AddedUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AddedUser")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// Changes what someone may do. Only for administrators, and not for
/// themselves.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct UpdateUser {
    /// Whom.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
    /// `administrator`, `operator`, `viewer` or `member`.
    #[proto(2)]
    pub role: String,
}

impl Validate for UpdateUser {
    fn validate(&self) -> Result<()> {
        match role_problem(&self.role) {
            Some(p) => Err(Error::invalid(p.1, [p])),
            None => Ok(()),
        }
    }
}

/// Removes someone from the team, which keeps the links they made. They
/// can be brought back for a day. Only for administrators.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct RemoveUser {
    /// Whom.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
}

/// Brings back someone removed less than a day ago. Only for
/// administrators.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct RestoreUser {
    /// Whom.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
}

/// Gives someone a new password and signs them out everywhere. Only for
/// administrators, and not for themselves.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct ResetPassword {
    /// Whose.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
}

/// A password the server made, which is never shown again.
#[derive(Clone, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct NewPassword {
    /// The password.
    #[proto(1)]
    pub password: String,
}

impl std::fmt::Debug for NewPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewPassword").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_and_permissions_are_named() {
        for r in Role::ALL {
            assert_eq!(Role::named(r.name()), Some(r));
        }
        for p in Permission::ALL {
            assert_eq!(Permission::named(p.name()), Some(p));
        }
        assert_eq!(Role::named("admin"), None);
    }

    #[test]
    fn new_users_are_checked() {
        let add = |email: &str, role: &str| {
            let (email, role) = (email.to_owned(), role.to_owned());
            AddUser { email, role }.validate()
        };
        assert!(add(" ann@example.com ", "viewer").is_ok());
        let e = add("ann", "boss").unwrap_err();
        assert!(e.fields.contains_key("email") && e.fields.contains_key("role"));
    }
}
