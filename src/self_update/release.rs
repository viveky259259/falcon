//! Release discovery: GitHub API queries, JSON parsing and platform asset naming.

use anyhow::{bail, Context, Result};
use std::env;

use super::*;

pub(super) fn platform_archive_label(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("windows", "x86_64") => Some("windows-x64"),
        _ => None,
    }
}

/// Release archives are `.zip` on Windows and `.tar.gz` everywhere else.
pub(super) fn archive_extension(os: &str) -> &'static str {
    if os == "windows" {
        "zip"
    } else {
        "tar.gz"
    }
}

pub(super) fn asset_name_for(version: &str, os: &str, arch: &str) -> Option<String> {
    platform_archive_label(os, arch)
        .map(|label| format!("falcon-{}-{}.{}", version, label, archive_extension(os)))
}

pub(super) fn platform_asset_name(version: &str) -> Option<String> {
    asset_name_for(version, env::consts::OS, env::consts::ARCH)
}

pub(super) fn fetch_json(url: &str) -> Result<String> {
    if let Ok(output) = std::process::Command::new("gh")
        .args(["api", url.trim_start_matches("https://api.github.com/")])
        .output()
    {
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).to_string());
        }
    }

    let output = std::process::Command::new("curl")
        .args(["-sSL"])
        .args(CURL_HTTPS_ONLY)
        .args(["-H", "Accept: application/vnd.github+json", url])
        .output()
        .context("Failed to run curl")?;

    if !output.status.success() {
        bail!(
            "HTTP request failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub(super) fn parse_release(json: &str) -> Result<ReleaseInfo> {
    let tag = extract_json_string(json, "tag_name").unwrap_or_default();
    let body = extract_json_string(json, "body").unwrap_or_default();
    let version = tag.strip_prefix('v').unwrap_or(&tag).to_string();

    let mut assets = Vec::new();
    let mut remaining = json;
    while let Some(idx) = remaining.find("\"browser_download_url\"") {
        let after = &remaining[idx..];
        if let Some(url) = extract_json_string(after, "browser_download_url") {
            let name = url.rsplit('/').next().unwrap_or("").to_string();
            let size = extract_json_number(after, "size").unwrap_or(0);
            assets.push(AssetInfo {
                name,
                download_url: url,
                size,
            });
        }
        remaining = &remaining[idx + 24..];
    }

    Ok(ReleaseInfo {
        tag,
        version,
        assets,
        body,
    })
}

pub(super) fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let idx = json.find(&pattern)?;
    let after_key = &json[idx + pattern.len()..];
    let colon_idx = after_key.find(':')?;
    let after_colon = after_key[colon_idx + 1..].trim_start();

    if !after_colon.starts_with('"') {
        return None;
    }

    let content = &after_colon[1..];
    let mut end = 0;
    let bytes = content.as_bytes();
    while end < bytes.len() {
        if bytes[end] == b'"' && (end == 0 || bytes[end - 1] != b'\\') {
            break;
        }
        end += 1;
    }

    Some(content[..end].replace("\\n", "\n").replace("\\\"", "\""))
}

pub(super) fn extract_json_number(json: &str, key: &str) -> Option<u64> {
    let pattern = format!("\"{}\"", key);
    let idx = json.find(&pattern)?;
    let after_key = &json[idx + pattern.len()..];
    let colon_idx = after_key.find(':')?;
    let after_colon = after_key[colon_idx + 1..].trim_start();

    let end = after_colon
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after_colon.len());
    after_colon[..end].parse().ok()
}

pub fn fetch_latest_release() -> Result<ReleaseInfo> {
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        GITHUB_REPO
    );
    let json = fetch_json(&url)?;

    if json.contains("\"Not Found\"") || json.contains("\"message\"") {
        bail!("No releases found for {}", GITHUB_REPO);
    }

    parse_release(&json)
}

/// A release tag is a version like `0.7.0` or `v0.7.0-beta.1`. Anything
/// else would be spliced into the GitHub API URL and fail with a confusing
/// curl error, so reject it up front.
pub(super) fn is_plausible_version(version: &str) -> bool {
    let core = version.strip_prefix('v').unwrap_or(version);
    core.starts_with(|c: char| c.is_ascii_digit())
        && core
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

pub fn fetch_release_by_tag(version: &str) -> Result<ReleaseInfo> {
    if !is_plausible_version(version) {
        bail!(
            "'{}' is not a version — expected something like 0.7.0 (see `falcon x update --list`)",
            version
        );
    }
    let tag = if version.starts_with('v') {
        version.to_string()
    } else {
        format!("v{}", version)
    };

    let url = format!(
        "https://api.github.com/repos/{}/releases/tags/{}",
        GITHUB_REPO, tag
    );
    let json = fetch_json(&url)?;

    if json.contains("\"Not Found\"") {
        bail!("Release {} not found", tag);
    }

    parse_release(&json)
}

pub fn list_available_versions() -> Result<Vec<String>> {
    let url = format!(
        "https://api.github.com/repos/{}/releases?per_page=20",
        GITHUB_REPO
    );
    let json = fetch_json(&url)?;

    let mut versions = Vec::new();
    let mut remaining = &json[..];
    while let Some(tag) = extract_json_string(remaining, "tag_name") {
        versions.push(tag.clone());
        if let Some(idx) = remaining.find(&format!("\"tag_name\":\"{}\"", tag)) {
            remaining = &remaining[idx + 10..];
        } else {
            break;
        }
    }

    Ok(versions)
}
