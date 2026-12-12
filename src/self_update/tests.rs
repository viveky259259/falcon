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
    let source = include_str!("install.rs");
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
