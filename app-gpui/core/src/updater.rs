//! GitHub Releases based update check.
//!
//! The legacy v2 app used the Tauri updater with a signed `latest.json`.
//! v3 keeps the same release channel and exposes a check that can later be
//! extended with a downloaded, signature-verified installer.

use serde::Deserialize;

const LATEST_RELEASE: &str =
    "https://api.github.com/repos/MikanseiLaboratory/vmix-utility/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub notes: String,
    pub url: String,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
}

pub async fn check(current: &str) -> Result<UpdateInfo, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("vmix-utility/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("HTTP client: {error}"))?;
    let response = client
        .get(LATEST_RELEASE)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("GitHub Releases: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub Releases returned {}",
            response.status().as_u16()
        ));
    }
    let release: Release = response
        .json()
        .await
        .map_err(|error| format!("GitHub release JSON: {error}"))?;
    let latest = release
        .tag_name
        .trim_start_matches("gpui-")
        .trim_start_matches('v')
        .to_string();
    let available = version_tuple(&latest) > version_tuple(current);
    Ok(UpdateInfo {
        current: current.to_string(),
        latest,
        available,
        notes: release.body,
        url: release.html_url,
    })
}

fn version_tuple(version: &str) -> (u64, u64, u64) {
    let version = version.trim().trim_start_matches('v');
    let mut parts = version.split('.');
    let major = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .map(|part| {
            part.chars()
                .take_while(|character| character.is_ascii_digit())
                .collect::<String>()
        })
        .and_then(|part| part.parse::<u64>().ok())
        .unwrap_or(0);
    (major, minor, patch)
}

#[cfg(test)]
mod tests {
    use super::version_tuple;

    #[test]
    fn parses_versions() {
        assert_eq!(version_tuple("3.0.0"), (3, 0, 0));
        assert_eq!(version_tuple("v3.1.2-beta.1"), (3, 1, 2));
        assert_eq!(version_tuple("garbage"), (0, 0, 0));
    }

    #[test]
    fn compares_versions() {
        assert!(version_tuple("3.0.1") > version_tuple("3.0.0"));
        assert!(version_tuple("3.1.0") > version_tuple("3.0.9"));
        assert_eq!(version_tuple("3.0.0"), version_tuple("v3.0.0"));
    }
}
