//! GitHub Releases based update check.
//!
//! The legacy v2 app used the Tauri updater with a signed `latest.json`.
//! v3 keeps the same release channel and exposes a check that can later be
//! extended with a downloaded, signature-verified installer.

use serde::Deserialize;

/// v2/v3 updater public key (minisign).
const UPDATE_PUBKEY: &str = "RWQSb97KBBvqC5+FfrM9TKv3GhdNnWwRG2zJrzmwzhQpz19UxgAgkKPp";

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
    /// Detached minisign signature for the installer, when published.
    pub download_signature_url: Option<String>,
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
    let installer = select_installer(&release.assets);
    Ok(UpdateInfo {
        current: current.to_string(),
        latest,
        available,
        notes: release.body,
        url: release.html_url,
        download_url: installer.map(|asset| asset.browser_download_url.clone()),
        download_checksum: installer.and_then(|asset| asset.digest.clone()),
        download_signature_url: installer
            .and_then(|asset| select_signature(&release.assets, asset)),
    })
}

fn select_signature(assets: &[ReleaseAsset], installer: &ReleaseAsset) -> Option<String> {
    let names = [
        format!("{}.sig", installer.name),
        format!("{}.minisig", installer.name),
    ];
    assets
        .iter()
        .find(|asset| names.iter().any(|name| name == &asset.name))
        .map(|asset| asset.browser_download_url.clone())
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
        .or_else(|| {
            installers
                .iter()
                .find(|asset| asset.name.to_lowercase().ends_with(".exe"))
        })
        .or_else(|| installers.first())
        .copied()
}

/// Download the installer to a temporary directory. Signature verification is
/// intentionally left to the release pipeline for now.
pub async fn download(
    url: &str,
    checksum: Option<&str>,
    signature_url: Option<&str>,
) -> Result<std::path::PathBuf, String> {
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
    let signature = match signature_url {
        Some(signature_url) => {
            let response = client
                .get(signature_url)
                .send()
                .await
                .map_err(|error| format!("Download update signature: {error}"))?;
            if !response.status().is_success() {
                return Err(format!(
                    "Download update signature returned {}",
                    response.status().as_u16()
                ));
            }
            Some(
                response
                    .text()
                    .await
                    .map_err(|error| format!("Read update signature: {error}"))?,
            )
        }
        None => None,
    };
    match signature.as_deref() {
        Some(signature) => verify_minisign(&bytes, signature)?,
        None => return Err("Update is not signed".to_string()),
    }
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
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Create update directory: {error}"))?;
    let path = directory.join(name);
    std::fs::write(&path, &bytes).map_err(|error| format!("Write update: {error}"))?;
    Ok(path)
}

fn verify_minisign(data: &[u8], signature: &str) -> Result<(), String> {
    let public_key = minisign_verify::PublicKey::from_base64(UPDATE_PUBKEY)
        .map_err(|error| format!("Update public key: {error}"))?;
    let signature = minisign_verify::Signature::decode(signature.trim())
        .map_err(|error| format!("Update signature: {error}"))?;
    public_key
        .verify(data, &signature, true)
        .map_err(|error| format!("Update signature mismatch: {error}"))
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
    use super::{ReleaseAsset, select_installer, version_tuple};

    #[test]
    fn parses_versions() {
        assert_eq!(version_tuple("3.0.0"), (3, 0, 0));
        assert_eq!(version_tuple("v3.1.2-beta.1"), (3, 1, 2));
        assert_eq!(version_tuple("garbage"), (0, 0, 0));
    }

    #[test]
    fn public_key_parses() {
        assert!(minisign_verify::PublicKey::from_base64(super::UPDATE_PUBKEY).is_ok());
        assert!(minisign_verify::PublicKey::from_base64("not a key").is_err());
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
