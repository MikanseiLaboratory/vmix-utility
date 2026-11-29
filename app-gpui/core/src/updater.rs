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
    /// Prefer the Windows installer asset when the release provides one.
    pub download_url: Option<String>,
    /// GitHub asset digest, e.g. `sha256:...`.
    pub download_checksum: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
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
        download_url: select_installer(&release.assets).map(|asset| asset.browser_download_url.clone()),
        download_checksum: select_installer(&release.assets).and_then(|asset| asset.digest.clone()),
    })
}

fn select_installer(assets: &[ReleaseAsset]) -> Option<&ReleaseAsset> {
    let installers: Vec<&ReleaseAsset> = assets
        .iter()
        .filter(|asset| {
            let name = asset.name.to_lowercase();
            name.ends_with(".exe") || name.ends_with(".msi")
        })
        .collect();
    installers
        .iter()
        .find(|asset| {
            let name = asset.name.to_lowercase();
            name.ends_with(".exe") && (name.contains("setup") || name.contains("installer"))
        })
        .or_else(|| installers.iter().find(|asset| asset.name.to_lowercase().ends_with(".exe")))
        .or_else(|| installers.first())
        .copied()
}

/// Download the installer to a temporary directory. Signature verification is
/// intentionally left to the release pipeline for now.
pub async fn download(url: &str, checksum: Option<&str>) -> Result<std::path::PathBuf, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("vmix-utility/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("HTTP client: {error}"))?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Download update: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Download update returned {}",
            response.status().as_u16()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("Read update: {error}"))?;
    if let Some(checksum) = checksum {
        if let Some(expected) = checksum.strip_prefix("sha256:") {
            use sha2::{Digest, Sha256};
            let actual = format!("{:x}", Sha256::digest(&bytes));
            if !actual.eq_ignore_ascii_case(expected) {
                return Err("Update checksum mismatch".to_string());
            }
        }
    }
    let name = url
        .split('/')
        .next_back()
        .unwrap_or("vmix-utility-update.exe")
        .split('?')
        .next()
        .unwrap_or("vmix-utility-update.exe")
        .to_string();
    let directory = std::env::temp_dir().join("vmix-utility-updates");
    std::fs::create_dir_all(&directory).map_err(|error| format!("Create update directory: {error}"))?;
    let path = directory.join(name);
    std::fs::write(&path, &bytes).map_err(|error| format!("Write update: {error}"))?;
    Ok(path)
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
    use super::{select_installer, version_tuple, ReleaseAsset};

    #[test]
    fn parses_versions() {
        assert_eq!(version_tuple("3.0.0"), (3, 0, 0));
        assert_eq!(version_tuple("v3.1.2-beta.1"), (3, 1, 2));
        assert_eq!(version_tuple("garbage"), (0, 0, 0));
    }

    #[test]
    fn selects_windows_installer() {
        let assets = vec![
            ReleaseAsset {
                name: "vmix-utility_3.0.0_x64.msi".to_string(),
                browser_download_url: "https://example/msi".to_string(),
                digest: None,
            },
            ReleaseAsset {
                name: "vmix-utility_3.0.0_x64-setup.exe".to_string(),
                browser_download_url: "https://example/setup".to_string(),
                digest: Some("sha256:abc".to_string()),
            },
        ];
        let selected = select_installer(&assets).expect("installer");
        assert_eq!(selected.browser_download_url, "https://example/setup");
        assert_eq!(selected.digest.as_deref(), Some("sha256:abc"));
        assert!(select_installer(&[]).is_none());
    }

    #[test]
    fn compares_versions() {
        assert!(version_tuple("3.0.1") > version_tuple("3.0.0"));
        assert!(version_tuple("3.1.0") > version_tuple("3.0.9"));
        assert_eq!(version_tuple("3.0.0"), version_tuple("v3.0.0"));
    }
}
