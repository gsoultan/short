//! An HTTP client for addresses people give us: it never connects to a
//! private network, whatever their DNS says.

use std::time::Duration;

use ureq::Agent;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use crate::domain::is_private_ip;

/// Resolves names as usual and drops every private address. The client
/// connects to exactly what this returns, so a name cannot change its
/// answer between the check and the connection.
#[derive(Debug, Default)]
struct PublicOnly(DefaultResolver);

impl Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        let mut public = self.empty();
        for addr in all.iter().filter(|a| !is_private_ip(a.ip())) {
            public.push(*addr);
        }
        if public.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(public)
    }
}

/// A client that takes 10 seconds at most and follows no redirects.
/// `private` allows private addresses, for development.
#[must_use]
pub fn client(private: bool) -> Agent {
    let config = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        // A proxy would do the name lookup itself.
        .proxy(None)
        .user_agent("short-webhooks/1")
        .build();
    if private {
        return Agent::new_with_config(config);
    }
    Agent::with_parts(config, DefaultConnector::default(), PublicOnly::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_refused() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        for host in ["127.0.0.1", "localhost", "[::1]"] {
            let e = client(false)
                .get(format!("http://{host}:{port}/"))
                .call()
                .unwrap_err();
            assert!(
                matches!(e, ureq::Error::HostNotFound | ureq::Error::Io(_)),
                "{host}: {e}"
            );
        }
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err(), "nothing may connect");
    }
}
