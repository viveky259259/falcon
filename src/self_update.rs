use anyhow::{bail, Context, Result};
use colored::Colorize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::version_util::version_cmp;

const GITHUB_REPO: &str = "viveky259259/falcon";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Release asset listing `sha256  filename` for every archive in the release.
const CHECKSUMS_ASSET: &str = "SHA256SUMS";
/// Refuse plain-HTTP URLs and redirects, and anything older than TLS 1.2.
const CURL_HTTPS_ONLY: [&str; 5] = ["--proto", "=https", "--proto-redir", "=https", "--tlsv1.2"];

#[derive(Debug)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub assets: Vec<AssetInfo>,
    pub body: String,
}

#[derive(Debug)]
pub struct AssetInfo {
    pub name: String,
    pub download_url: String,
    pub size: u64,
}

fn platform_archive_label(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("windows", "x86_64") => Some("windows-x64"),
        _ => None,
    }
}

/// Release archives are `.zip` on Windows and `.tar.gz` everywhere else.
fn archive_extension(os: &str) -> &'static str {
    if os == "windows" {
        "zip"
    } else {
        "tar.gz"
    }
}

fn asset_name_for(version: &str, os: &str, arch: &str) -> Option<String> {
    platform_archive_label(os, arch)
        .map(|label| format!("falcon-{}-{}.{}", version, label, archive_extension(os)))
}

fn platform_asset_name(version: &str) -> Option<String> {
    asset_name_for(version, env::consts::OS, env::consts::ARCH)
}

fn fetch_json(url: &str) -> Result<String> {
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

fn parse_release(json: &str) -> Result<ReleaseInfo> {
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

fn extract_json_string(json: &str, key: &str) -> Option<String> {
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

fn extract_json_number(json: &str, key: &str) -> Option<u64> {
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
fn is_plausible_version(version: &str) -> bool {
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

fn current_exe_path() -> Result<PathBuf> {
    env::current_exe().context("Cannot determine current executable path")
}

/// Download `url` to `dest`. Release assets are public, so no credentials are
/// sent; curl is restricted to HTTPS and fails on HTTP error statuses so an
/// error page is never saved as an archive.
fn download_file(url: &str, dest: &Path) -> Result<()> {
    if let Some(api_path) = url.strip_prefix("https://api.github.com/") {
        let via_gh = std::process::Command::new("gh")
            .args([
                "api",
                api_path,
                "--method",
                "GET",
                "-H",
                "Accept: application/octet-stream",
            ])
            .stdout(std::fs::File::create(dest).context("Cannot create temp file")?)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if via_gh {
            return Ok(());
        }
    }

    let status = std::process::Command::new("curl")
        .args(["-fsSL"])
        .args(CURL_HTTPS_ONLY)
        .arg("-o")
        .arg(dest)
        .arg(url)
        .status()
        .context("Failed to run curl")?;
    if !status.success() {
        bail!("Download failed from {}", url);
    }
    Ok(())
}

/// The lowercase SHA-256 that `sums` (sha256sum/shasum output) lists for
/// `asset_name`, if any.
fn expected_checksum(sums: &str, asset_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        let well_formed = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
        (well_formed && name == asset_name).then(|| hash.to_ascii_lowercase())
    })
}

fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path).context("Cannot open downloaded archive")?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).context("Cannot hash downloaded archive")?;
    Ok(format!("{:x}", hasher.finalize()))
}

/// Fail unless `archive` hashes to the value `sums` lists for `asset_name`.
fn verify_archive(archive: &Path, sums: &str, asset_name: &str) -> Result<()> {
    let expected = expected_checksum(sums, asset_name)
        .with_context(|| format!("{} has no entry for {}", CHECKSUMS_ASSET, asset_name))?;
    let actual = sha256_file(archive)?;
    if actual != expected {
        bail!(
            "Checksum mismatch for {}: expected {}, got {}. The download was discarded.",
            asset_name,
            expected,
            actual
        );
    }
    Ok(())
}

fn current_binary_name(exe_path: &Path) -> Result<String> {
    let name = exe_path
        .file_name()
        .and_then(|name| name.to_str())
        .context("Cannot determine current executable name")?;
    Ok(name.to_string())
}

/// The `tar` to run. On Windows this is the bsdtar that ships in System32
/// (Windows 10 1803 and later), which reads zip archives too; a GNU tar from
/// Git for Windows or MSYS earlier on PATH would not.
fn tar_program() -> std::ffi::OsString {
    if cfg!(windows) {
        if let Some(root) = env::var_os("SystemRoot") {
            let system_tar = Path::new(&root).join("System32").join("tar.exe");
            if system_tar.is_file() {
                return system_tar.into_os_string();
            }
        }
    }
    "tar".into()
}

/// The flag that reads `archive`: `-z` for gzip, nothing for zip, which
/// bsdtar recognises by its contents.
fn archive_read_flag(archive: &Path, mode: char) -> String {
    let is_zip = archive
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
    if is_zip {
        format!("-{mode}f")
    } else {
        format!("-{mode}zf")
    }
}

fn extract_binary_from_archive(archive: &Path, binary_name: &str, dest: &Path) -> Result<()> {
    let list = std::process::Command::new(tar_program())
        .arg(archive_read_flag(archive, 't'))
        .arg(archive)
        .output()
        .context("Failed to list release archive")?;

    if !list.status.success() {
        bail!(
            "Failed to inspect release archive: {}",
            String::from_utf8_lossy(&list.stderr)
        );
    }

    let suffix = format!("/{}", binary_name);
    let member = String::from_utf8_lossy(&list.stdout)
        .lines()
        .find(|line| line.ends_with(&suffix) || *line == binary_name)
        .map(str::to_string)
        .with_context(|| {
            format!(
                "Release archive did not contain {} in the expected package directory",
                binary_name
            )
        })?;

    let status = std::process::Command::new(tar_program())
        .arg(archive_read_flag(archive, 'x'))
        .arg(archive)
        .arg("-O")
        .arg(member)
        .stdout(std::fs::File::create(dest).context("Cannot create extracted binary")?)
        .status()
        .context("Failed to extract release archive")?;

    if !status.success() {
        bail!("Failed to extract {} from release archive", binary_name);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dest, fs::Permissions::from_mode(0o755))?;
    }

    Ok(())
}

/// Download `asset` and the release's SHA256SUMS, verify, then swap the
/// running binary. Refuses releases that publish no checksums.
fn install_verified(release: &ReleaseInfo, asset: &AssetInfo) -> Result<()> {
    let sums_asset = release
        .assets
        .iter()
        .find(|a| a.name == CHECKSUMS_ASSET)
        .with_context(|| {
            format!(
                "Release v{} publishes no {}; refusing to install an unverified binary. \
                 Install from source instead: cargo install falcon-flutter --version {}",
                release.version, CHECKSUMS_ASSET, release.version
            )
        })?;

    let exe_path = current_exe_path()?;
    let binary_name = current_binary_name(&exe_path)?;
    let tmp_path = exe_path.with_extension("update-tmp");
    let archive_ext = if asset.name.ends_with(".zip") {
        "update.zip"
    } else {
        "update.tar.gz"
    };
    let archive_path = exe_path.with_extension(archive_ext);
    let sums_path = exe_path.with_extension("update.sha256sums");

    println!(
        "  ⬇️  Downloading {} ({})...",
        asset.name.bright_cyan(),
        format_bytes(asset.size).dimmed()
    );
    let staged = stage_verified_binary(
        asset,
        sums_asset,
        &archive_path,
        &sums_path,
        &binary_name,
        &tmp_path,
    );
    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_file(&sums_path);
    if let Err(error) = staged {
        let _ = fs::remove_file(&tmp_path);
        return Err(error);
    }
    swap_binary(&exe_path, &tmp_path, &release.version)
}

fn stage_verified_binary(
    asset: &AssetInfo,
    sums_asset: &AssetInfo,
    archive: &Path,
    sums_path: &Path,
    binary_name: &str,
    dest: &Path,
) -> Result<()> {
    download_file(&asset.download_url, archive)?;
    download_file(&sums_asset.download_url, sums_path)?;
    let sums = fs::read_to_string(sums_path).context("Cannot read downloaded SHA256SUMS")?;
    verify_archive(archive, &sums, &asset.name)?;
    println!("  🔒 Checksum verified against {}", CHECKSUMS_ASSET);
    extract_binary_from_archive(archive, binary_name, dest)
}

/// Swap `new_binary` into `exe_path`. Windows will not delete or overwrite a
/// running program but will rename it, so the old binary is moved aside
/// first. On Windows it cannot be deleted while it runs, so it stays as
/// `<name>.backup` until the next update removes it.
fn swap_binary(exe_path: &Path, new_binary: &Path, version: &str) -> Result<()> {
    let backup_path = exe_path.with_extension("backup");
    let _ = fs::remove_file(&backup_path);
    if exe_path.exists() {
        fs::rename(exe_path, &backup_path).context("Failed to backup current binary")?;
    }
    match fs::rename(new_binary, exe_path) {
        Ok(_) => {
            let _ = fs::remove_file(&backup_path);
            println!("  ✅ Updated to {}", format!("v{}", version).green().bold());
            Ok(())
        }
        Err(e) => {
            if backup_path.exists() {
                let _ = fs::rename(&backup_path, exe_path);
            }
            let _ = fs::remove_file(new_binary);
            bail!("Failed to replace binary: {}. Restored backup.", e);
        }
    }
}

pub fn check_for_update() -> Result<Option<ReleaseInfo>> {
    let release = fetch_latest_release()?;
    if version_cmp(&release.version, CURRENT_VERSION) == std::cmp::Ordering::Greater {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

pub fn run_update(target_version: Option<&str>) -> Result<()> {
    println!();
    println!(
        "  🦅 {} {}",
        "falcon".bright_blue().bold(),
        "Self-Update".bold()
    );
    println!(
        "  📌 Current version: {}",
        format!("v{}", CURRENT_VERSION).bright_cyan()
    );
    println!();

    let release = if let Some(ver) = target_version {
        println!("  🔍 Fetching release {}...", ver.bright_cyan());
        fetch_release_by_tag(ver)?
    } else {
        println!("  🔍 Checking for latest release...");
        match fetch_latest_release() {
            Ok(r) => r,
            Err(_) => {
                println!();
                println!("  📭 No releases published yet on GitHub.");
                println!(
                    "     Build from source: {}",
                    "cargo install --git https://github.com/viveky259259/falcon".dimmed()
                );
                println!();
                print_build_from_source_options();
                return Ok(());
            }
        }
    };

    let target_ver = &release.version;
    let current_cmp = version_cmp(target_ver, CURRENT_VERSION);

    match current_cmp {
        std::cmp::Ordering::Equal => {
            println!(
                "  ✅ Already on the latest version: {}",
                format!("v{}", CURRENT_VERSION).green()
            );
            println!();
            return Ok(());
        }
        std::cmp::Ordering::Less => {
            println!(
                "  ⚠️  Target version {} is {} than current {}",
                format!("v{}", target_ver).yellow(),
                "older".yellow(),
                format!("v{}", CURRENT_VERSION).bright_cyan()
            );
            println!("     Proceeding with downgrade...");
            println!();
        }
        std::cmp::Ordering::Greater => {
            println!(
                "  📦 New version available: {} → {}",
                format!("v{}", CURRENT_VERSION).dimmed(),
                format!("v{}", target_ver).green().bold()
            );
            println!();
        }
    }

    let Some(asset_name) = platform_asset_name(target_ver) else {
        println!(
            "  📭 No pre-built binary for {}-{} in release v{}",
            env::consts::OS.yellow(),
            env::consts::ARCH.yellow(),
            target_ver
        );
        println!();
        print_build_from_source_options();
        println!();
        return Ok(());
    };
    let matching_asset = release.assets.iter().find(|a| a.name == asset_name);

    match matching_asset {
        Some(asset) => install_verified(&release, asset)?,
        None => {
            println!(
                "  📭 No pre-built binary for {} in release v{}",
                asset_name.yellow(),
                target_ver
            );
            println!();
            print_build_from_source_options();
            println!();

            if !release.assets.is_empty() {
                println!("  📋 Available binaries in this release:");
                for asset in &release.assets {
                    println!(
                        "     {} ({})",
                        asset.name.dimmed(),
                        format_bytes(asset.size).dimmed()
                    );
                }
            }
        }
    }

    if !release.body.is_empty() {
        println!();
        println!("  📝 {}", "Release Notes:".bold());
        for line in release.body.lines().take(15) {
            println!("     {}", line);
        }
    }

    println!();
    Ok(())
}

pub fn print_version_info() {
    println!();
    println!(
        "  🦅 {} {}",
        "falcon".bright_blue().bold(),
        "Version Info".bold()
    );
    println!(
        "  📌 Version:  {}",
        format!("v{}", CURRENT_VERSION).bright_cyan()
    );
    println!("  🖥  Platform: {}-{}", env::consts::OS, env::consts::ARCH);
    println!(
        "  📦 Binary:   {}",
        current_exe_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "unknown".into())
            .dimmed()
    );
    println!(
        "  🏠 Repo:     {}",
        format!("https://github.com/{}", GITHUB_REPO).dimmed()
    );
    println!();
}

pub fn print_available_versions() -> Result<()> {
    println!();
    println!(
        "  🦅 {} {}",
        "falcon".bright_blue().bold(),
        "Available Versions".bold()
    );
    println!();

    let versions = list_available_versions()?;
    if versions.is_empty() {
        println!("  📭 No releases published yet.");
        println!();
        print_build_from_source_options();
    } else {
        for (i, tag) in versions.iter().enumerate() {
            let ver = tag.strip_prefix('v').unwrap_or(tag);
            let current = ver == CURRENT_VERSION;
            let marker = if current {
                " ◀ current".green().to_string()
            } else {
                String::new()
            };
            let ver_display = if current {
                format!("v{}", ver).green().bold().to_string()
            } else {
                format!("v{}", ver).to_string()
            };
            println!(
                "  {:<4} {}{}",
                format!("#{}", i + 1).dimmed(),
                ver_display,
                marker
            );
        }
    }

    println!();
    Ok(())
}

fn print_build_from_source_options() {
    println!("  🔧 {} Install from source:", "Alternative:".dimmed());
    println!(
        "     {}",
        "cargo install --git https://github.com/viveky259259/falcon".bright_blue()
    );
    println!("     {} Install specific version:", "or".dimmed());
    println!(
        "     {}",
        "cargo install --git https://github.com/viveky259259/falcon --tag v0.2.0".bright_blue()
    );
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        archive_read_flag, asset_name_for, expected_checksum, extract_binary_from_archive,
        fetch_release_by_tag, install_verified, is_plausible_version, platform_archive_label,
        platform_asset_name, swap_binary, verify_archive, version_cmp, AssetInfo, ReleaseInfo,
    };
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn platform_labels_match_release_archive_names() {
        assert_eq!(
            platform_archive_label("macos", "aarch64"),
            Some("macos-arm64")
        );
        assert_eq!(platform_archive_label("macos", "x86_64"), Some("macos-x64"));
        assert_eq!(platform_archive_label("linux", "x86_64"), Some("linux-x64"));
        assert_eq!(
            platform_archive_label("windows", "x86_64"),
            Some("windows-x64")
        );
        assert_eq!(platform_archive_label("linux", "aarch64"), None);
        assert_eq!(platform_archive_label("windows", "aarch64"), None);
    }

    #[test]
    fn windows_gets_a_zip_and_other_platforms_a_tarball() {
        assert_eq!(
            asset_name_for("1.2.3", "windows", "x86_64").as_deref(),
            Some("falcon-1.2.3-windows-x64.zip")
        );
        assert_eq!(
            asset_name_for("1.2.3", "linux", "x86_64").as_deref(),
            Some("falcon-1.2.3-linux-x64.tar.gz")
        );
        assert_eq!(asset_name_for("1.2.3", "freebsd", "x86_64"), None);
    }

    #[test]
    fn zip_archives_are_read_without_the_gzip_flag() {
        assert_eq!(
            archive_read_flag(Path::new("a/falcon.update.zip"), 't'),
            "-tf"
        );
        assert_eq!(archive_read_flag(Path::new("a/FALCON.ZIP"), 'x'), "-xf");
        assert_eq!(
            archive_read_flag(Path::new("a/falcon.update.tar.gz"), 'x'),
            "-xzf"
        );
    }

    #[test]
    fn swap_replaces_the_binary_and_clears_an_old_backup() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("falcon.exe");
        let new = temp.path().join("falcon.update-tmp");
        let stale = temp.path().join("falcon.backup");
        fs::write(&exe, "old").unwrap();
        fs::write(&new, "new").unwrap();
        fs::write(&stale, "older").unwrap();

        swap_binary(&exe, &new, "1.2.3").unwrap();

        assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
        assert!(!new.exists());
        assert!(!stale.exists());
    }

    #[test]
    fn platform_asset_name_uses_release_tarball_shape() {
        let asset = platform_asset_name("1.2.3");

        if let Some(asset) = asset {
            assert!(asset.starts_with("falcon-1.2.3-"));
            assert!(asset.ends_with(".tar.gz") || asset.ends_with(".zip"));
            assert!(!asset.contains("apple-darwin"));
            assert!(!asset.contains("unknown-linux-gnu"));
        }
    }

    #[test]
    fn extracts_current_binary_from_release_archive() {
        let temp = tempfile::tempdir().unwrap();
        let package = temp.path().join("falcon-1.2.3-linux-x64");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("falcon"), "binary").unwrap();
        fs::write(package.join("falcon-lsp"), "lsp").unwrap();
        fs::write(package.join("falcon-mcp"), "mcp").unwrap();

        let archive = temp.path().join("falcon-1.2.3-linux-x64.tar.gz");
        let status = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(temp.path())
            .arg("falcon-1.2.3-linux-x64")
            .status()
            .unwrap();
        assert!(status.success());

        let extracted = temp.path().join("falcon-extracted");
        extract_binary_from_archive(&archive, "falcon", &extracted).unwrap();

        assert_eq!(fs::read_to_string(extracted).unwrap(), "binary");
    }

    /// bsdtar, the system tar on macOS and Windows, writes and reads zip. GNU
    /// tar on Linux does neither, and Linux releases are tarballs.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn extracts_current_binary_from_a_windows_zip() {
        let temp = tempfile::tempdir().unwrap();
        let package = temp.path().join("falcon-1.2.3-windows-x64");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("falcon.exe"), "binary").unwrap();
        fs::write(package.join("falcon-mcp.exe"), "mcp").unwrap();

        let archive = temp.path().join("falcon-1.2.3-windows-x64.zip");
        let status = Command::new(super::tar_program())
            .arg("-a")
            .arg("-cf")
            .arg(&archive)
            .arg("-C")
            .arg(temp.path())
            .arg("falcon-1.2.3-windows-x64")
            .status()
            .unwrap();
        assert!(status.success());

        let extracted = temp.path().join("falcon-extracted");
        extract_binary_from_archive(&archive, "falcon.exe", &extracted).unwrap();

        assert_eq!(fs::read_to_string(extracted).unwrap(), "binary");
    }

    #[test]
    fn version_compare_handles_v_prefix() {
        assert_eq!(version_cmp("v1.2.3", "1.2.2"), std::cmp::Ordering::Greater);
        assert_eq!(version_cmp("1.2.3", "v1.2.3"), std::cmp::Ordering::Equal);
        assert_eq!(version_cmp("1.2.3", "1.3.0"), std::cmp::Ordering::Less);
    }

    #[test]
    fn malformed_versions_are_rejected_before_any_request() {
        for ok in ["0.7.0", "v0.7.0", "1.0.0-beta.1", "1.0.0+build"] {
            assert!(is_plausible_version(ok), "{ok} should be accepted");
        }
        for bad in ["not a version", "", "v", "latest", "0.7.0/../x", "1.0 0"] {
            assert!(!is_plausible_version(bad), "{bad:?} should be rejected");
        }
        let err = fetch_release_by_tag("not a version").unwrap_err();
        assert!(err.to_string().contains("is not a version"), "{err}");
    }

    const ARCHIVE: &str = "falcon-1.2.3-linux-x64.tar.gz";
    // An arbitrary well-formed digest for parser tests; not the hash of anything.
    const ARCHIVE_SHA: &str = "6d4c4e3a1bd06e6d1d1b4bbc57d3a2eb7d1d7c2cfa0b5b4a1b8e1b0f6c5d3e2a";

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(bytes))
    }

    #[test]
    fn expected_checksum_finds_the_named_archive() {
        let sums = format!(
            "{}  falcon-1.2.3-macos-arm64.tar.gz\n{}  {}\n",
            "a".repeat(64),
            ARCHIVE_SHA,
            ARCHIVE
        );
        assert_eq!(
            expected_checksum(&sums, ARCHIVE).as_deref(),
            Some(ARCHIVE_SHA)
        );
    }

    #[test]
    fn expected_checksum_accepts_binary_mode_marker_and_uppercase() {
        let sums = format!("{} *{}\n", ARCHIVE_SHA.to_uppercase(), ARCHIVE);
        assert_eq!(
            expected_checksum(&sums, ARCHIVE).as_deref(),
            Some(ARCHIVE_SHA)
        );
    }

    #[test]
    fn expected_checksum_rejects_missing_or_malformed_entries() {
        assert_eq!(expected_checksum("", ARCHIVE), None);
        let other = format!("{}  falcon-other.tar.gz\n", ARCHIVE_SHA);
        assert_eq!(expected_checksum(&other, ARCHIVE), None);
        let short = format!("abc123  {}\n", ARCHIVE);
        assert_eq!(expected_checksum(&short, ARCHIVE), None);
        let not_hex = format!("{}  {}\n", "z".repeat(64), ARCHIVE);
        assert_eq!(expected_checksum(&not_hex, ARCHIVE), None);
    }

    #[test]
    fn verify_archive_accepts_a_matching_download() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join(ARCHIVE);
        fs::write(&archive, b"archive-bytes").unwrap();
        let sums = format!("{}  {}\n", sha256_hex(b"archive-bytes"), ARCHIVE);
        verify_archive(&archive, &sums, ARCHIVE).unwrap();
    }

    #[test]
    fn verify_archive_rejects_a_tampered_download() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join(ARCHIVE);
        fs::write(&archive, b"tampered").unwrap();
        let sums = format!("{}  {}\n", sha256_hex(b"archive-bytes"), ARCHIVE);
        let error = verify_archive(&archive, &sums, ARCHIVE).unwrap_err();
        assert!(error.to_string().contains("Checksum mismatch"), "{error}");
    }

    #[test]
    fn verify_archive_rejects_an_unlisted_archive() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join(ARCHIVE);
        fs::write(&archive, b"archive-bytes").unwrap();
        let sums = format!("{}  falcon-other.tar.gz\n", sha256_hex(b"archive-bytes"));
        let error = verify_archive(&archive, &sums, ARCHIVE).unwrap_err();
        assert!(error.to_string().contains("no entry"), "{error}");
    }

    #[test]
    fn install_refuses_a_release_without_checksums() {
        let release = ReleaseInfo {
            tag: "v1.2.3".into(),
            version: "1.2.3".into(),
            assets: vec![AssetInfo {
                name: ARCHIVE.into(),
                download_url: "https://example.invalid/archive".into(),
                size: 1,
            }],
            body: String::new(),
        };
        let error = install_verified(&release, &release.assets[0]).unwrap_err();
        assert!(
            error.to_string().contains("publishes no SHA256SUMS"),
            "{error}"
        );
    }

    #[test]
    fn download_path_never_sends_credentials_or_plain_http() {
        let source = include_str!("self_update.rs");
        let download = &source[source.find("fn download_file").unwrap()..];
        let download = &download[..download.find("\n}\n").unwrap()];
        assert!(
            !download.contains("auth"),
            "download_file must not read tokens"
        );
        assert!(!download.contains("Authorization"));
        assert!(download.contains("CURL_HTTPS_ONLY"));
        assert!(download.contains("-fsSL"));
    }
}
