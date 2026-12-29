//! The releases of this program on GitHub: which is the newest, and
//! whether a file is really from one.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use kakarot::{Error, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sigstore_verify::trust_root::{SigstoreInstance, TrustedRoot};
use sigstore_verify::types::Bundle;
use sigstore_verify::{VerificationPolicy, verify};
use ureq::Agent;

use crate::domain::{Version, VersionInfo, now};
use crate::usecase::hex;
use crate::usecase::ports::Releases;

/// The workflow that builds releases. Whatever `UPDATE_URL` says, only
/// what this one built is installed.
const BUILDER: &str = "https://github.com/gsoultan/short/.github/workflows/release.yml";
/// Who says which workflow signed something.
const ISSUER: &str = "https://token.actions.githubusercontent.com";
const UNPROVEN: &str = "the download is not proven to be a release of short";
/// The largest answer that is read, and the largest package.
const MAX_ANSWER: u64 = 8 << 20;
const MAX_PACKAGE: u64 = 256 << 20;
/// How long the updater may take; longer than systemd lets it.
const PATIENCE: Duration = Duration::from_secs(16 * 60);

fn failed(what: &str, e: impl std::fmt::Display) -> Error {
    Error::internal_msg(format!("{what}: {e}"))
}

/// What went wrong, without what a caller of the API would be told
/// instead.
#[must_use]
pub fn why(e: &Error) -> String {
    use std::error::Error as _;
    e.source()
        .map_or_else(|| e.message.to_string(), ToString::to_string)
}

/// What asks the web about releases.
#[must_use]
pub fn client() -> Agent {
    let config = Agent::config_builder()
        .user_agent("short")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(5 * 60)))
        .build();
    Agent::new_with_config(config)
}

fn get(agent: &Agent, url: &str, most: u64) -> Result<Vec<u8>> {
    let what = format!("get {url}");
    let mut answer = agent.get(url).call().map_err(|e| failed(&what, e))?;
    let body = answer.body_mut().with_config().limit(most).read_to_vec();
    body.map_err(|e| failed(&what, e))
}

fn get_json(agent: &Agent, url: &str) -> Result<Value> {
    let body = get(agent, url, MAX_ANSWER)?;
    serde_json::from_slice(&body).map_err(|e| failed(&format!("read {url}"), e))
}

/// A release.
#[derive(Clone, Debug)]
pub struct Release {
    /// Its version.
    pub version: Version,
    /// The page about it.
    pub page: String,
    /// The names and addresses of its files.
    files: Vec<(String, String)>,
}

impl Release {
    fn read(v: &Value) -> Option<Release> {
        let text = |v: &Value, name: &str| v[name].as_str().map(str::to_owned);
        let version = Version::parse(v["tag_name"].as_str()?.strip_prefix('v')?)?;
        let files = v["assets"].as_array()?.iter();
        // It becomes a link in the app.
        let page = text(v, "html_url").filter(|u| u.starts_with("https://"));
        version.is_final().then_some(Release {
            version,
            page: page.unwrap_or_default(),
            files: files
                .filter_map(|f| Some((text(f, "name")?, text(f, "browser_download_url")?)))
                .collect(),
        })
    }

    /// The newest release, leaving out prereleases.
    ///
    /// # Errors
    /// When it cannot be read.
    pub fn newest(agent: &Agent, api: &str) -> Result<Release> {
        let url = format!("{api}/releases/latest");
        Release::read(&get_json(agent, &url)?).ok_or_else(|| failed(&url, "that is no release"))
    }

    /// Get one of its files, and make sure that it is genuine.
    ///
    /// # Errors
    /// When it cannot be had, or anything about it is not as it must be.
    pub fn download(&self, agent: &Agent, api: &str, name: &str) -> Result<Vec<u8>> {
        let (_, url) = self
            .files
            .iter()
            .find(|(n, _)| n == name)
            .ok_or_else(|| Error::internal_msg(format!("the release has no {name}")))?;
        let file = get(agent, url, MAX_PACKAGE)?;
        let hash = hex(&Sha256::digest(&file));
        // GitHub knows nothing of a file that was tampered with.
        let proofs = get_json(agent, &format!("{api}/attestations/sha256:{hash}"))
            .map_err(|e| failed(UNPROVEN, why(&e)))?;
        prove(&file, self.version, &proofs)?;
        Ok(file)
    }
}

/// Check that this program's release workflow built `file` from the tag of
/// `version`. `proofs` are the attestations GitHub has for it: each has a
/// signature, and a certificate that says which workflow made it, logged
/// where anyone can see it.
fn prove(file: &[u8], version: Version, proofs: &Value) -> Result<()> {
    let root = TrustedRoot::from_embedded(SigstoreInstance::PublicGood)
        .map_err(|e| failed("read the keys that prove a release", e))?;
    // The version is in it, so an old release cannot pass for a new one.
    let builder = format!("{BUILDER}@refs/tags/v{version}");
    let policy = VerificationPolicy::new(builder.as_str(), ISSUER);
    let mut problem = "GitHub has no signature for it".to_owned();
    for proof in proofs["attestations"].as_array().into_iter().flatten() {
        let checked = Bundle::from_json(&proof["bundle"].to_string())
            .map_err(|e| e.to_string())
            .and_then(|b| verify(file, &b, &policy, &root).map_err(|e| e.to_string()));
        match checked {
            Ok(_) => return Ok(()),
            Err(e) => problem = e,
        }
    }
    Err(failed(UNPROVEN, problem))
}

#[derive(Default)]
struct State {
    newest: Option<Release>,
    checked_at: i64,
    check_failed: bool,
    /// When the updater was asked to install a release.
    asked_at: Option<SystemTime>,
}

/// The releases on GitHub, and the way to the updater. The server may not
/// change its own program: it can only ask the updater, which runs as
/// root, to look for itself. See [`crate::updater`].
pub struct GitHub {
    version: &'static str,
    api: Option<String>,
    request: Option<PathBuf>,
    problem: Option<PathBuf>,
    agent: Agent,
    state: Mutex<State>,
}

impl GitHub {
    /// `version` is the one that runs. The rest is as in
    /// [`crate::config::Config`].
    #[must_use]
    pub fn new(
        version: &'static str,
        api: Option<String>,
        request: Option<PathBuf>,
        problem: Option<PathBuf>,
    ) -> GitHub {
        GitHub {
            version,
            api,
            request,
            problem,
            agent: client(),
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the updater said went wrong, and when.
    fn problem(&self) -> Option<(SystemTime, String)> {
        let path = self.problem.as_ref()?;
        let at = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
        let text = std::fs::read_to_string(path).ok()?.trim().to_owned();
        (!text.is_empty()).then_some((at, text))
    }
}

impl Releases for GitHub {
    fn known(&self) -> VersionInfo {
        let mine = Version::parse(self.version);
        let s = self.state();
        let newest = s.newest.as_ref();
        let is_newer = matches!((mine, newest), (Some(mine), Some(n)) if n.version > mine);
        let mut problem = self.problem();
        let mut installing = false;
        if let Some(asked_at) = s.asked_at {
            // What it said about an earlier try.
            problem = problem.filter(|(at, _)| *at >= asked_at);
            if problem.is_none() {
                installing = asked_at.elapsed().is_ok_and(|t| t < PATIENCE);
                if !installing {
                    let m = "The updater did not answer. Its log is in: journalctl -u short-update";
                    problem = Some((asked_at, m.to_owned()));
                }
            }
        }
        VersionInfo {
            version: self.version.to_owned(),
            newest: newest.map(|n| n.version.to_string()).unwrap_or_default(),
            is_newer,
            notes_url: newest.map(|n| n.page.clone()).unwrap_or_default(),
            checked_at: s.checked_at,
            check_failed: s.check_failed,
            checks: self.api.is_some(),
            can_install: self.api.is_some() && self.request.is_some() && mine.is_some(),
            installing: is_newer && installing,
            // Once the newest version runs, how it got there is no matter.
            problem: problem.filter(|_| is_newer).map_or(String::new(), |p| p.1),
            auto_update: false,
        }
    }

    fn check(&self) {
        let Some(api) = &self.api else { return };
        let newest = Release::newest(&self.agent, api);
        let mut s = self.state();
        s.check_failed = newest.is_err();
        match newest {
            Ok(n) => {
                s.newest = Some(n);
                s.checked_at = now();
            }
            Err(e) => eprintln!("look for a new release: {e}"),
        }
    }

    fn install(&self) -> Result<()> {
        let path = self
            .request
            .as_ref()
            .ok_or_else(|| Error::internal_msg("UPDATE_REQUEST is not set"))?;
        // Before the file is there, since the updater may be quick.
        let mut s = self.state();
        let asked_at = SystemTime::now();
        std::fs::write(path, "").map_err(|e| failed(&format!("write {}", path.display()), e))?;
        s.asked_at = Some(asked_at);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hash of `short_1.1.0_amd64.deb`, and GitHub's proof of it.
    const HASH: &str = "9d9d88365bad86dc79e86448cd708250faabda2dffc97e4414dfba7e03d350d5";
    const PROOF: &str = include_str!("../../tests/data/attestation-1.1.0.json");

    fn check_hash(hash: &str, version: &str, builder: &str) -> std::result::Result<(), String> {
        let proofs: Value = serde_json::from_str(PROOF).unwrap();
        let bundle = Bundle::from_json(&proofs["attestations"][0]["bundle"].to_string()).unwrap();
        let root = TrustedRoot::from_embedded(SigstoreInstance::PublicGood).unwrap();
        let policy =
            VerificationPolicy::new(format!("{builder}@refs/tags/v{version}").as_str(), ISSUER);
        let hash = sigstore_verify::types::Sha256Hash::from_hex(hash).unwrap();
        verify(hash, &bundle, &policy, &root)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn a_real_release_is_proven() {
        check_hash(HASH, "1.1.0", BUILDER).unwrap();
        // Another file, another version, another repository.
        check_hash(&HASH.replace('9', "8"), "1.1.0", BUILDER).unwrap_err();
        check_hash(HASH, "1.2.0", BUILDER).unwrap_err();
        check_hash(HASH, "1.1.0", &BUILDER.replace("gsoultan", "someone")).unwrap_err();
    }

    #[test]
    fn anything_else_is_refused() {
        let v = Version::parse("1.1.0").unwrap();
        let mut proofs: Value = serde_json::from_str(PROOF).unwrap();
        assert!(prove(b"not the package", v, &proofs).is_err());
        let e = prove(b"x", v, &serde_json::json!({})).unwrap_err();
        assert_eq!(
            why(&e),
            format!("{UNPROVEN}: GitHub has no signature for it")
        );
        proofs["attestations"][0]["bundle"] = Value::Null;
        assert!(prove(b"x", v, &proofs).is_err());
    }

    fn release(tag: &str) -> Option<Release> {
        Release::read(&serde_json::json!({
            "tag_name": tag, "html_url": "javascript:alert(1)", "assets": [],
        }))
    }

    #[test]
    fn only_final_releases_count() {
        assert_eq!(release("v1.2.3").unwrap().page, "");
        for bad in ["v1.2.3-rc.1", "1.2.3", "v1", "nightly"] {
            assert!(release(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn asking_the_updater() {
        let dir = tempfile::tempdir().unwrap();
        let (request, problem) = (dir.path().join("request"), dir.path().join("problem"));
        std::fs::write(&problem, "from last week\n").unwrap();
        let old = SystemTime::now() - Duration::from_secs(60);
        let touch = |at| {
            let f = std::fs::File::options()
                .append(true)
                .open(&problem)
                .unwrap();
            f.set_modified(at).unwrap();
        };
        touch(old);
        let g = GitHub::new(
            "1.1.0",
            Some("http://unused.example".into()),
            Some(request.clone()),
            Some(problem.clone()),
        );
        assert!(!g.known().is_newer && g.known().can_install && g.known().problem.is_empty());
        g.state().newest = release("v1.2.0");
        assert!(g.known().is_newer);
        assert_eq!(g.known().problem, "from last week");

        g.install().unwrap();
        assert!(request.exists() && g.known().installing);
        assert_eq!(g.known().problem, "");
        touch(SystemTime::now() + Duration::from_secs(1));
        assert!(!g.known().installing);
        assert_eq!(g.known().problem, "from last week");

        touch(old);
        g.state().asked_at = Some(SystemTime::now() - PATIENCE);
        // `old` is newer than that; without it there was no answer.
        std::fs::remove_file(&problem).unwrap();
        assert!(!g.known().installing && g.known().problem.contains("did not answer"));

        // Built from source, or without an updater.
        let dev = GitHub::new("dev", Some(String::new()), Some(request), None);
        dev.state().newest = release("v1.2.0");
        assert!(!dev.known().is_newer && !dev.known().can_install);
        assert_eq!(dev.known().newest, "1.2.0");
        assert!(
            !GitHub::new("1.1.0", Some(String::new()), None, None)
                .known()
                .can_install
        );
    }
}
