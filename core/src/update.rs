// SPDX-License-Identifier: GPL-3.0-or-later
//! The "Check for updates" action: one blocking request to GitHub's latest-release API,
//! made only when the user asks. Nothing here runs in the background.

use crate::about::{RELEASES_URL, REPO_URL, VERSION};
use std::cmp::Ordering;
use std::time::Duration;

const LATEST_URL: &str = "https://api.github.com/repos/cagaozer/claude-usage-widget-mini/releases/latest";
use crate::source::USER_AGENT;

#[derive(Debug, Clone, PartialEq)]
pub enum UpdateStatus {
    UpToDate(String),
    Available { version: String, url: String },
    Failed(String),
}

impl UpdateStatus {
    /// One line for the face to show.
    pub fn message(&self) -> String {
        match self {
            UpdateStatus::UpToDate(v) => format!("You're up to date (v{v})."),
            UpdateStatus::Available { version, .. } => format!("Version {version} is available."),
            UpdateStatus::Failed(why) => format!("Couldn't check for updates: {why}"),
        }
    }

    /// Where to send the user: the release page when an update is available, else the
    /// releases list.
    pub fn url(&self) -> &str {
        match self {
            UpdateStatus::Available { url, .. } => url,
            _ => RELEASES_URL,
        }
    }
}

/// The one HTTP request, behind a trait so tests never use the network.
pub trait Http {
    /// GET the latest-release JSON. `Err` is a short human reason.
    fn get_latest(&self) -> Result<String, String>;
}

struct UreqHttp;

impl Http for UreqHttp {
    fn get_latest(&self) -> Result<String, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut resp = agent
            .get(LATEST_URL)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| e.to_string())?;
        let status = resp.status().as_u16();
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        resp.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|e| e.to_string())
    }
}

/// Parse "1.2.3" / "v0.10" into numeric parts. `None` if any part isn't a number.
fn parse_version(s: &str) -> Option<Vec<u64>> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    if s.is_empty() {
        return None;
    }
    s.split('.').map(|p| p.parse::<u64>().ok()).collect()
}

/// Compare the running version with a release tag. `None` if either isn't a plain
/// dotted number. Missing trailing parts count as zero ("0.2" == "0.2.0").
pub fn compare(current: &str, tag: &str) -> Option<Ordering> {
    let (a, b) = (parse_version(current)?, parse_version(tag)?);
    let n = a.len().max(b.len());
    let at = |v: &Vec<u64>, i: usize| v.get(i).copied().unwrap_or(0);
    Some((0..n).map(|i| at(&a, i).cmp(&at(&b, i))).find(|o| o.is_ne()).unwrap_or(Ordering::Equal))
}

/// Check against a given backend and running version.
fn check_version(http: &impl Http, current: &str) -> UpdateStatus {
    let body = match http.get_latest() {
        Ok(b) => b,
        Err(e) => return UpdateStatus::Failed(e),
    };
    let json: serde_json::Value = match serde_json::from_str(&body) {
        Ok(j) => j,
        Err(_) => return UpdateStatus::Failed("unexpected reply from GitHub".into()),
    };
    let Some(tag) = json.get("tag_name").and_then(|t| t.as_str()) else {
        return UpdateStatus::Failed("unexpected reply from GitHub".into());
    };
    match compare(current, tag) {
        None => UpdateStatus::Failed(format!("unrecognised version \"{tag}\"")),
        Some(Ordering::Less) => {
            let url = json
                .get("html_url")
                .and_then(|u| u.as_str())
                .filter(|u| is_repo_url(u))
                .unwrap_or(RELEASES_URL);
            let version = tag.trim().trim_start_matches(['v', 'V']).to_string();
            UpdateStatus::Available { version, url: url.to_string() }
        }
        Some(_) => UpdateStatus::UpToDate(current.to_string()),
    }
}

/// Only pages under this repo, in plain URL characters, are ever opened: faces hand the
/// URL to the system's opener, and quotes, spaces or `&` must never reach a shell.
fn is_repo_url(u: &str) -> bool {
    u.strip_prefix(REPO_URL).is_some_and(|rest| rest.starts_with('/'))
        && u.chars().all(|c| c.is_ascii_alphanumeric() || "/:._~%-".contains(c))
}

pub fn check_with(http: &impl Http) -> UpdateStatus {
    check_version(http, VERSION)
}

/// Blocking; run on a worker thread.
pub fn check() -> UpdateStatus {
    check_with(&UreqHttp)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Result<String, String>);
    impl Http for Fake {
        fn get_latest(&self) -> Result<String, String> {
            self.0.clone()
        }
    }
    fn ok(body: &str) -> Fake {
        Fake(Ok(body.to_string()))
    }
    fn run(body: &str) -> UpdateStatus {
        check_version(&ok(body), "0.1.1")
    }

    #[test]
    fn compare_handles_prefix_and_numeric_order() {
        assert_eq!(compare("0.1.1", "v0.2.0"), Some(Ordering::Less));
        assert_eq!(compare("0.1.1", "0.1.1"), Some(Ordering::Equal));
        assert_eq!(compare("0.1.1", "v0.1.0"), Some(Ordering::Greater));
        assert_eq!(compare("0.9.0", "0.10.0"), Some(Ordering::Less));
        assert_eq!(compare("0.2", "0.2.0"), Some(Ordering::Equal));
        assert_eq!(compare("0.1.1", "nightly"), None);
        assert_eq!(compare("0.1.1", "v1.0-beta"), None);
        assert_eq!(compare("0.1.1", ""), None);
    }

    #[test]
    fn newer_tag_is_available_with_release_url() {
        let st = run(r#"{"tag_name":"v0.2.0","html_url":"https://github.com/cagaozer/claude-usage-widget-mini/releases/tag/v0.2.0"}"#);
        assert_eq!(
            st,
            UpdateStatus::Available {
                version: "0.2.0".into(),
                url: "https://github.com/cagaozer/claude-usage-widget-mini/releases/tag/v0.2.0".into()
            }
        );
        assert_eq!(st.message(), "Version 0.2.0 is available.");
        assert!(st.url().ends_with("v0.2.0"));
    }

    #[test]
    fn equal_or_older_is_up_to_date() {
        for tag in ["v0.1.1", "0.1.1", "v0.1.0"] {
            let st = run(&format!(r#"{{"tag_name":"{tag}","html_url":"{REPO_URL}/releases/x"}}"#));
            assert_eq!(st, UpdateStatus::UpToDate("0.1.1".into()), "{tag}");
        }
        assert_eq!(UpdateStatus::UpToDate("0.1.1".into()).message(), "You're up to date (v0.1.1).");
        assert_eq!(UpdateStatus::UpToDate("0.1.1".into()).url(), RELEASES_URL);
    }

    #[test]
    fn garbage_tag_or_missing_fields_fail() {
        assert!(matches!(run(r#"{"tag_name":"latest"}"#), UpdateStatus::Failed(_)));
        assert!(matches!(run(r#"{"html_url":"x"}"#), UpdateStatus::Failed(_)));
        assert!(matches!(run("not json"), UpdateStatus::Failed(_)));
        assert!(matches!(run(r#"{"tag_name":7}"#), UpdateStatus::Failed(_)));
    }

    #[test]
    fn missing_html_url_falls_back_to_releases() {
        let st = run(r#"{"tag_name":"v0.3.0"}"#);
        assert_eq!(st, UpdateStatus::Available { version: "0.3.0".into(), url: RELEASES_URL.into() });
    }

    #[test]
    fn foreign_url_is_not_trusted() {
        let st = run(r#"{"tag_name":"v0.3.0","html_url":"https://evil.example/releases"}"#);
        assert_eq!(st.url(), RELEASES_URL);
        let st = run(r#"{"tag_name":"v0.3.0","html_url":"https://github.com/cagaozer/claude-usage-widget-mini-evil/x"}"#);
        // Shares the repo URL as a string prefix but is a different repository.
        assert_eq!(st.url(), RELEASES_URL);
        for bad in ["/releases/x&calc", "/releases/x y", "/releases/x\"q", "/releases/x^y"] {
            let json = format!(r#"{{"tag_name":"v0.3.0","html_url":{}}}"#, serde_json::json!(format!("{REPO_URL}{bad}")));
            assert_eq!(run(&json).url(), RELEASES_URL, "{bad}");
        }
        let ok = format!(r#"{{"tag_name":"v0.3.0","html_url":"{REPO_URL}/releases/tag/v0.3.0"}}"#);
        assert_eq!(run(&ok).url(), format!("{REPO_URL}/releases/tag/v0.3.0"));
    }

    #[test]
    fn http_error_is_failed() {
        let st = check_version(&Fake(Err("HTTP 403".into())), "0.1.1");
        assert_eq!(st, UpdateStatus::Failed("HTTP 403".into()));
        assert_eq!(st.message(), "Couldn't check for updates: HTTP 403");
        assert_eq!(st.url(), RELEASES_URL);
    }
}
