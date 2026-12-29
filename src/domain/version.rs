use kinetio_http::protobuf::Message;

/// The version of a release. A final one is newer than its candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    numbers: [u32; 3],
    is_final: bool,
}

impl Version {
    /// Read `1.2.3`, or `1.2.3-rc.1` and the like, which count as one.
    /// `None` for anything else, such as `dev`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Version> {
        let (numbers, rest) = match text.split_once('-') {
            Some((n, rest)) => (n, Some(rest)),
            None => (text, None),
        };
        let mut parts = numbers.split('.').map(|n| {
            let plain = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| n.parse().ok()).flatten()
        });
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Version {
            numbers,
            is_final: rest.is_none(),
        })
    }

    /// Whether it is a release, not a candidate for one.
    #[must_use]
    pub fn is_final(&self) -> bool {
        self.is_final
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.numbers;
        write!(f, "{a}.{b}.{c}{}", if self.is_final { "" } else { "-pre" })
    }
}

/// Reads which version the server is. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct GetVersion {}

/// Looks for a newer version now. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct CheckVersion {}

/// Installs the newest version. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct InstallVersion {}

/// Chooses whether new versions are installed without asking. Only for
/// admins.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct SetAutoUpdate {
    /// Whether they are.
    #[proto(1)]
    pub on: bool,
}

/// The version of the server, and what is known of newer ones.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct VersionInfo {
    /// The version that runs; `dev` for one built from source.
    #[proto(1)]
    pub version: String,
    /// The newest release; empty when not known.
    #[proto(2)]
    pub newest: String,
    /// Whether that is newer than the one that runs.
    #[proto(3)]
    pub is_newer: bool,
    /// The page that says what is new in it.
    #[proto(4)]
    pub notes_url: String,
    /// When the newest release was last looked up (Unix seconds); 0 for
    /// never.
    #[proto(5)]
    pub checked_at: i64,
    /// Whether the last try to look it up failed.
    #[proto(6)]
    pub check_failed: bool,
    /// Whether releases are looked up at all; `UPDATE_URL` can turn that
    /// off.
    #[proto(7)]
    pub checks: bool,
    /// Whether the server can have a release installed.
    #[proto(8)]
    pub can_install: bool,
    /// Whether one is being installed now.
    #[proto(9)]
    pub installing: bool,
    /// Why the last one was not installed; empty when nothing went wrong.
    #[proto(10)]
    pub problem: String,
    /// Whether new releases are installed without asking.
    #[proto(11)]
    pub auto_update: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_ordered() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("1.10.0") > v("1.9.9"));
        assert!(v("1.3.0") > v("1.3.0-rc.1") && v("1.3.0-rc.1") > v("1.2.9"));
        assert_eq!(v("1.2.3").to_string(), "1.2.3");
        for bad in [
            "dev", "", "1.2", "1.2.3.4", "1.2.x", "1.2.+3", "v1.2.3", "1.2.3/..",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }
}
