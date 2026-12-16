//! Looks for a newer release of Marge on GitHub.
//!
//! One anonymous request to the public GitHub API, nothing else: no
//! identifier, no data about the machine or the disk, only a user agent
//! naming Marge and its version. Disabled with `--no-update-check` or the
//! `MARGE_NO_UPDATE_CHECK` environment variable.

use std::fmt;
use std::time::Duration;

use crate::{Error, Result};

/// Public page of the project.
pub const REPOSITORY: &str = "https://github.com/florent-haffner/Marge";
/// Latest published release (drafts and pre-releases excluded by GitHub).
const LATEST_API: &str = "https://api.github.com/repos/florent-haffner/Marge/releases/latest";
/// A slow or unreachable network must not keep a thread busy for long.
const TIMEOUT: Duration = Duration::from_secs(10);

/// `major.minor.patch`, compared field by field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// `1.2.3` or `v1.2.3`; anything else (pre-release suffix included) is
    /// refused, so that a parsed tag is always safe to put in a URL.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.strip_prefix('v').unwrap_or(s);
        let mut parts = s.split('.').map(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse::<u64>().ok())
                .flatten()
        });
        let v = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(v)
    }

    /// Version of this build.
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Whether this binary was built by the release workflow. A local build
/// (`dev`) is the newest code there is: it is never offered an update.
pub fn is_release_build() -> bool {
    env!("MARGE_CHANNEL") == "release"
}

/// Commit a local build was made from (empty for releases or without git).
pub fn commit() -> &'static str {
    env!("MARGE_COMMIT")
}

/// "0.2.1", or "0.2.1 · dev 28056ff" for a local build.
pub fn build_label() -> String {
    let v = env!("CARGO_PKG_VERSION");
    match (is_release_build(), commit()) {
        (true, _) => v.to_owned(),
        (false, "") => format!("{v} · dev"),
        (false, c) => format!("{v} · dev {c}"),
    }
}

/// A published release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
}

impl Release {
    /// Its page on GitHub, built from the parsed version only: nothing from
    /// the server's answer ends up in the opened URL.
    pub fn url(&self) -> String {
        format!("{REPOSITORY}/releases/tag/v{}", self.version)
    }
}

/// The release described by GitHub's JSON answer, if it is a final one.
pub fn parse_release(json: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let flag = |k: &str| v.get(k).and_then(serde_json::Value::as_bool) == Some(true);
    if flag("draft") || flag("prerelease") {
        return None;
    }
    let version = Version::parse(v.get("tag_name")?.as_str()?)?;
    Some(Release { version })
}

/// `release` if it is newer than `current`.
pub fn newer(release: Option<Release>, current: Version) -> Option<Release> {
    release.filter(|r| r.version > current)
}

/// Whether the user turned the check off (`MARGE_NO_UPDATE_CHECK` set to
/// anything but empty or `0`).
pub fn disabled_by_env() -> bool {
    std::env::var_os("MARGE_NO_UPDATE_CHECK").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Asks GitHub for the latest release; `Some` only when it is newer than this
/// build and `published` says this system's file is out. No release published
/// yet is not an error.
pub fn check(published: impl Fn(Version) -> bool) -> Result<Option<Release>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(format!("Marge/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let response = agent
        .get(LATEST_API)
        .header("Accept", "application/vnd.github+json")
        .call();
    let mut response = match response {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(Error::Network(Box::new(e))),
    };
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| Error::Network(Box::new(e)))?;
    // A release is announced once this system's file is published: just after
    // the tag, it is still being built for a few minutes.
    Ok(newer(parse_release(&body), Version::current()).filter(|r| published(r.version)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare_numerically() {
        assert_eq!(Version::parse("v1.2.3"), Some(Version(1, 2, 3)));
        assert_eq!(Version::parse("0.10.0"), Some(Version(0, 10, 0)));
        assert!(Version(0, 10, 0) > Version(0, 9, 9));
        assert_eq!(Version(1, 0, 2).to_string(), "1.0.2");
        for bad in [
            "",
            "v1.2",
            "1.2.3.4",
            "1.2.3-beta",
            "v1..3",
            "1.2.x",
            "+1.2.3",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn only_final_releases_count() {
        let json = |extra: &str| format!(r#"{{"tag_name":"v0.3.1","html_url":"x"{extra}}}"#);
        let r = parse_release(&json("")).expect("release");
        assert_eq!(r.version, Version(0, 3, 1));
        assert_eq!(r.url(), format!("{REPOSITORY}/releases/tag/v0.3.1"));
        assert_eq!(parse_release(&json(r#","prerelease":true"#)), None);
        assert_eq!(parse_release(&json(r#","draft":true"#)), None);
        assert_eq!(parse_release(r#"{"tag_name":"nightly"}"#), None);
        assert_eq!(parse_release("not json"), None);
    }

    /// Real request to GitHub: `cargo test -- --ignored update::tests::github`.
    #[test]
    #[ignore = "needs the network"]
    fn github_answers_the_latest_release() {
        check(|_| true).expect("GitHub reachable");
    }

    #[test]
    fn only_a_newer_release_is_announced() {
        let r = |v| Some(Release { version: v });
        let current = Version(0, 2, 0);
        assert_eq!(newer(r(Version(0, 2, 1)), current), r(Version(0, 2, 1)));
        assert_eq!(newer(r(Version(0, 2, 0)), current), None);
        assert_eq!(newer(r(Version(0, 1, 9)), current), None);
        assert_eq!(newer(None, current), None);
    }
}
