//! Verified download, archive extraction and in-place binary swap.

use anyhow::{bail, Context, Result};
use colored::Colorize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;

pub(super) fn current_exe_path() -> Result<PathBuf> {
    env::current_exe().context("Cannot determine current executable path")
}

/// Download `url` to `dest`. Release assets are public, so no credentials are
/// sent; curl is restricted to HTTPS and fails on HTTP error statuses so an
/// error page is never saved as an archive.
pub(super) fn download_file(url: &str, dest: &Path) -> Result<()> {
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
pub(super) fn expected_checksum(sums: &str, asset_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        let well_formed = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
        (well_formed && name == asset_name).then(|| hash.to_ascii_lowercase())
    })
}

pub(super) fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path).context("Cannot open downloaded archive")?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).context("Cannot hash downloaded archive")?;
    Ok(format!("{:x}", hasher.finalize()))
}

/// Fail unless `archive` hashes to the value `sums` lists for `asset_name`.
pub(super) fn verify_archive(archive: &Path, sums: &str, asset_name: &str) -> Result<()> {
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

pub(super) fn current_binary_name(exe_path: &Path) -> Result<String> {
    let name = exe_path
        .file_name()
        .and_then(|name| name.to_str())
        .context("Cannot determine current executable name")?;
    Ok(name.to_string())
}

/// The `tar` to run. On Windows this is the bsdtar that ships in System32
/// (Windows 10 1803 and later), which reads zip archives too; a GNU tar from
/// Git for Windows or MSYS earlier on PATH would not.
pub(super) fn tar_program() -> std::ffi::OsString {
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
pub(super) fn archive_read_flag(archive: &Path, mode: char) -> String {
    let is_zip = archive
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
    if is_zip {
        format!("-{mode}f")
    } else {
        format!("-{mode}zf")
    }
}

pub(super) fn extract_binary_from_archive(
    archive: &Path,
    binary_name: &str,
    dest: &Path,
) -> Result<()> {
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
pub(super) fn install_verified(release: &ReleaseInfo, asset: &AssetInfo) -> Result<()> {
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

pub(super) fn stage_verified_binary(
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
pub(super) fn swap_binary(exe_path: &Path, new_binary: &Path, version: &str) -> Result<()> {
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
