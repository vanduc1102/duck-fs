//! Version information and self-upgrade support for the web UI.
//!
//! The web UI shows the running version and can ask the server to update the
//! on-disk binary to the latest GitHub release. The running process keeps its
//! old version until it is restarted.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tokio::fs;
use uuid::Uuid;
use walkdir::WalkDir;

pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/vanduc1102/duck-fs/releases/latest";
pub const VERSION_PATH: &str = "__duck-fs__/version";
pub const UPGRADE_PATH: &str = "__duck-fs__/upgrade";

const RELEASES_PAGE_URL: &str = "https://github.com/vanduc1102/duck-fs/releases";
const MAX_ARCHIVE_SIZE: usize = 256 * 1024 * 1024;

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct UpdateStatus {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub can_upgrade: bool,
    pub platform_supported: bool,
    pub release_url: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct UpgradeResult {
    pub status: String,
    pub current_version: String,
    pub version: String,
    pub restart_required: bool,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub async fn check_latest() -> UpdateStatus {
    let current_version = current_version();
    let platform_supported = target_triple().is_some();
    let client = match update_client() {
        Ok(client) => client,
        Err(err) => {
            return UpdateStatus {
                current_version,
                latest_version: None,
                update_available: false,
                can_upgrade: false,
                platform_supported,
                release_url: Some(RELEASES_PAGE_URL.to_string()),
                error: Some(err.to_string()),
            }
        }
    };
    let release = match fetch_latest_release(&client).await {
        Ok(release) => release,
        Err(err) => {
            return UpdateStatus {
                current_version,
                latest_version: None,
                update_available: false,
                can_upgrade: false,
                platform_supported,
                release_url: Some(RELEASES_PAGE_URL.to_string()),
                error: Some(err.to_string()),
            }
        }
    };
    let latest_version = normalize_version(&release.tag_name);
    let update_available = version_is_newer(&latest_version, &current_version);
    let asset = target_triple().and_then(|target| find_asset(&release, target));
    let mut error = None;
    if update_available && asset.is_none() {
        error = Some(if platform_supported {
            "No prebuilt binary is available for this platform in the latest release.".to_string()
        } else {
            "Self-upgrade is not supported on this platform.".to_string()
        });
    }
    UpdateStatus {
        current_version,
        latest_version: Some(latest_version),
        update_available,
        can_upgrade: update_available && asset.is_some(),
        platform_supported,
        release_url: Some(release_url(&release)),
        error,
    }
}

pub async fn upgrade_to_latest() -> Result<UpgradeResult> {
    let target = target_triple()
        .ok_or_else(|| anyhow!("Self-upgrade is not supported on this platform."))?;
    let client = update_client()?;
    let release = fetch_latest_release(&client).await?;
    let version = normalize_version(&release.tag_name);
    let current = current_version();
    if !version_is_newer(&version, &current) {
        return Ok(UpgradeResult {
            status: "up-to-date".to_string(),
            current_version: current,
            version,
            restart_required: false,
        });
    }
    let asset = find_asset(&release, target)
        .ok_or_else(|| anyhow!("No prebuilt binary is available for this platform."))?;
    let archive = download_asset(&client, asset).await?;
    let binary = extract_binary(&archive, asset).await?;
    replace_current_binary(&binary).await?;
    Ok(UpgradeResult {
        status: "upgraded".to_string(),
        current_version: current,
        version,
        restart_required: true,
    })
}

fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn update_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(120))
        .user_agent(format!("duck-fs/{}", current_version()))
        .build()
        .context("Failed to create HTTP client")
}

async fn fetch_latest_release(client: &reqwest::Client) -> Result<GithubRelease> {
    let url =
        std::env::var("DUCK_FS_RELEASE_API_URL").unwrap_or_else(|_| RELEASES_API_URL.to_string());
    let response = client
        .get(&url)
        .timeout(Duration::from_secs(15))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("Failed to contact GitHub for the latest release")?;
    if !response.status().is_success() {
        bail!(
            "Failed to check the latest release: GitHub returned {}",
            response.status()
        );
    }
    let body = response
        .bytes()
        .await
        .context("Failed to read GitHub release response")?;
    serde_json::from_slice::<GithubRelease>(&body)
        .context("Invalid response from GitHub release API")
}

async fn download_asset(client: &reqwest::Client, asset: &GithubAsset) -> Result<Vec<u8>> {
    let response = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .with_context(|| format!("Failed to download {}", asset.name))?;
    if !response.status().is_success() {
        bail!(
            "Failed to download {}: server returned {}",
            asset.name,
            response.status()
        );
    }
    if let Some(len) = response.content_length() {
        if len > MAX_ARCHIVE_SIZE as u64 {
            bail!("Release archive is too large to install");
        }
    }
    let bytes = response
        .bytes()
        .await
        .with_context(|| format!("Failed to read {}", asset.name))?;
    if bytes.len() > MAX_ARCHIVE_SIZE {
        bail!("Release archive is too large to install");
    }
    Ok(bytes.to_vec())
}

async fn extract_binary(archive: &[u8], asset: &GithubAsset) -> Result<(PathBuf, PathBuf)> {
    let temp_dir = std::env::temp_dir().join(format!("duck-fs-upgrade-{}", Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).await?;
    let archive_path = temp_dir.join(&asset.name);
    fs::write(&archive_path, archive).await?;

    let extract_dir = temp_dir.clone();
    let status = tokio::task::spawn_blocking(move || {
        Command::new("tar")
            .arg("-xf")
            .arg(&archive_path)
            .arg("-C")
            .arg(&extract_dir)
            .status()
    })
    .await
    .context("Failed to run tar")?
    .context("Failed to run tar; make sure tar is installed")?;
    if !status.success() {
        let _ = fs::remove_dir_all(&temp_dir).await;
        bail!("Failed to extract release archive: tar exited with {status}");
    }

    let bin_name = if cfg!(windows) {
        "duck-fs.exe"
    } else {
        "duck-fs"
    };
    let bin_path = WalkDir::new(&temp_dir)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .find(|entry| entry.file_type().is_file() && entry.file_name() == bin_name)
        .map(|entry| entry.into_path());
    match bin_path {
        Some(path) => Ok((path, temp_dir)),
        _ => {
            let _ = fs::remove_dir_all(&temp_dir).await;
            bail!("Release archive did not contain a {bin_name} binary");
        }
    }
}

async fn replace_current_binary((binary, temp_dir): &(PathBuf, PathBuf)) -> Result<()> {
    let result = replace_current_binary_inner(binary).await;
    let _ = fs::remove_dir_all(temp_dir).await;
    result
}

async fn replace_current_binary_inner(binary: &Path) -> Result<()> {
    let current_exe = std::env::current_exe().context("Failed to locate the running binary")?;
    let current_exe = fs::canonicalize(&current_exe).await.unwrap_or(current_exe);
    let parent = current_exe
        .parent()
        .ok_or_else(|| anyhow!("Running binary has no parent directory"))?;
    let file_name = current_exe
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("duck-fs");
    let staged = parent.join(format!(".{file_name}.upgrade-{}", Uuid::new_v4()));
    fs::copy(binary, &staged).await.with_context(|| {
        format!(
            "Failed to write new binary next to {}",
            current_exe.display()
        )
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
            .await
            .context("Failed to make the new binary executable")?;
    }

    #[cfg(unix)]
    {
        if let Err(err) = fs::rename(&staged, &current_exe).await {
            let _ = fs::remove_file(&staged).await;
            return Err(err).with_context(|| {
                format!(
                    "Failed to replace {}; check that the install directory is writable",
                    current_exe.display()
                )
            });
        }
    }

    #[cfg(windows)]
    {
        let backup = parent.join(format!(".{file_name}.old-{}", Uuid::new_v4()));
        fs::rename(&current_exe, &backup)
            .await
            .with_context(|| format!("Failed to move {} out of the way", current_exe.display()))?;
        if let Err(err) = fs::rename(&staged, &current_exe).await {
            let _ = fs::rename(&backup, &current_exe).await;
            let _ = fs::remove_file(&staged).await;
            return Err(err).with_context(|| {
                format!(
                    "Failed to replace {}; check that the install directory is writable",
                    current_exe.display()
                )
            });
        }
        // The old executable is still running, so removing it may fail on
        // Windows. It is harmless to leave the hidden backup behind.
        let _ = fs::remove_file(&backup).await;
    }

    Ok(())
}

fn release_url(release: &GithubRelease) -> String {
    release
        .html_url
        .clone()
        .unwrap_or_else(|| format!("{RELEASES_PAGE_URL}/tag/{}", release.tag_name))
}

fn normalize_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_string()
}

fn version_is_newer(latest: &str, current: &str) -> bool {
    let Some(latest_parts) = parse_version(latest) else {
        return false;
    };
    let Some(current_parts) = parse_version(current) else {
        return false;
    };
    let len = latest_parts.len().max(current_parts.len());
    for index in 0..len {
        let latest_part = latest_parts.get(index).copied().unwrap_or(0);
        let current_part = current_parts.get(index).copied().unwrap_or(0);
        if latest_part != current_part {
            return latest_part > current_part;
        }
    }
    false
}

fn parse_version(version: &str) -> Option<Vec<u64>> {
    let version = normalize_version(version);
    let core = version.split(['-', '+']).next()?;
    if core.is_empty() {
        return None;
    }
    core.split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect()
}

fn target_triple() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-musl"),
        ("linux", "arm") => Some("armv7-unknown-linux-musleabihf"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        ("windows", "aarch64") => Some("aarch64-pc-windows-msvc"),
        _ => None,
    }
}

fn find_asset<'a>(release: &'a GithubRelease, target: &str) -> Option<&'a GithubAsset> {
    let extension = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    let suffix = format!("-{target}.{extension}");
    release
        .assets
        .iter()
        .find(|asset| asset.name.ends_with(&suffix) && asset.name.starts_with("duck-fs-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(version_is_newer("1.0.10", "1.0.9"));
        assert!(version_is_newer("v1.1.0", "1.0.9"));
        assert!(version_is_newer("1.0.9.1", "1.0.9"));
        assert!(!version_is_newer("1.0.9", "1.0.9"));
        assert!(!version_is_newer("1.0.8", "1.0.9"));
        assert!(!version_is_newer("not-a-version", "1.0.9"));
    }

    #[test]
    fn finds_release_asset_for_target() {
        let release = GithubRelease {
            tag_name: "v1.0.10".to_string(),
            html_url: None,
            assets: vec![
                GithubAsset {
                    name: "duck-fs-v1.0.10-aarch64-unknown-linux-musl.tar.gz".to_string(),
                    browser_download_url: "https://example.com/aarch64.tar.gz".to_string(),
                },
                GithubAsset {
                    name: "duck-fs-v1.0.10-x86_64-unknown-linux-musl.tar.gz".to_string(),
                    browser_download_url: "https://example.com/x86_64.tar.gz".to_string(),
                },
            ],
        };
        let asset = find_asset(&release, "x86_64-unknown-linux-musl").unwrap();
        assert_eq!(
            asset.name,
            "duck-fs-v1.0.10-x86_64-unknown-linux-musl.tar.gz"
        );
        assert!(find_asset(&release, "aarch64-apple-darwin").is_none());
    }
}
