use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateAsset {
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub pub_date: Option<String>,
    pub notes: Option<String>,
    pub assets: HashMap<String, UpdateAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub sha256: String,
}

pub fn current_app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn default_update_manifest_url() -> String {
    option_env!("AUTODUB_UPDATE_URL")
        .unwrap_or("https://github.com/vozinpro/autodub/releases/latest/download/latest.json")
        .to_string()
}

pub fn platform_asset_key() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "windows-aarch64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "macos-aarch64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "macos-x86_64"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
    )))]
    {
        "unknown"
    }
}

pub fn parse_semver_tuple(ver: &str) -> Option<(u64, u64, u64)> {
    let clean = ver.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver_tuple(remote), parse_semver_tuple(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub async fn check_for_update(manifest_url: &str) -> Result<Option<AvailableUpdate>, String> {
    let url = manifest_url.trim();
    if url.is_empty() {
        return Ok(None);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("AutoDubTranslate/{}", current_app_version()))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Manifest HTTP {}", resp.status()));
    }
    let manifest: UpdateManifest = resp
        .json()
        .await
        .map_err(|e| format!("Invalid update manifest: {e}"))?;

    if !is_newer_version(&manifest.version, current_app_version()) {
        return Ok(None);
    }
    let key = platform_asset_key();
    let asset = manifest
        .assets
        .get(key)
        .ok_or_else(|| format!("No release binary for platform '{key}'"))?;
    Ok(Some(AvailableUpdate {
        version: manifest.version.trim_start_matches(['v', 'V']).to_string(),
        notes: manifest.notes.unwrap_or_default(),
        url: asset.url.clone(),
        sha256: asset.sha256.trim().to_ascii_lowercase(),
    }))
}

pub async fn download_verified_binary(update: &AvailableUpdate) -> Result<PathBuf, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(format!("AutoDubTranslate/{}", current_app_version()))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(&update.url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Read binary failed: {e}"))?;
    if bytes.len() < 1_000_000 {
        return Err("Downloaded file is unexpectedly small".into());
    }

    let actual_hash = sha256_hex(&bytes);
    if !update.sha256.is_empty() && actual_hash != update.sha256.to_ascii_lowercase() {
        return Err("SHA-256 verification failed".into());
    }

    let dir = update_staging_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Create update dir failed: {e}"))?;
    let staged_path = dir.join("AutoDubTranslate-update.exe");
    std::fs::write(&staged_path, &bytes).map_err(|e| format!("Write update file failed: {e}"))?;
    Ok(staged_path)
}

fn update_staging_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("AutoDubTranslate").join("update")
}

#[cfg(target_os = "windows")]
pub fn spawn_windows_self_replace_and_restart(staged_exe: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot resolve current exe: {e}"))?;
    let pid = std::process::id();
    let script_path = update_staging_dir().join("apply_update.ps1");

    let src_escaped = staged_exe.display().to_string().replace('\'', "''");
    let dst_escaped = current_exe.display().to_string().replace('\'', "''");
    let script = format!(
        "Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue\n\
         for ($i = 0; $i -lt 10; $i++) {{\n\
             try {{\n\
                 Move-Item -LiteralPath '{src_escaped}' -Destination '{dst_escaped}' -Force -ErrorAction Stop\n\
                 break\n\
             }} catch {{\n\
                 Start-Sleep -Milliseconds 350\n\
             }}\n\
         }}\n\
         Start-Process -FilePath '{dst_escaped}'\n"
    );
    std::fs::write(&script_path, script).map_err(|e| format!("Write updater script failed: {e}"))?;

    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Launch updater failed: {e}"))?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn spawn_windows_self_replace_and_restart(_staged_exe: &Path) -> Result<(), String> {
    Err("Self-replace binary updater is only used for standalone Windows builds".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(is_newer_version("v0.2.0", "0.1.9"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.0.9", "0.1.0"));
    }

    #[test]
    fn hashes_sha256_accurately() {
        assert_eq!(
            sha256_hex(b"hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
