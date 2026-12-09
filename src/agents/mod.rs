//! AGENTS.md generators.
//!
//! Two outputs:
//! 1. A root AGENTS.md for the falcon repo itself, mirroring the conventions
//!    in CLAUDE.md so non-Claude agents (Codex, Cursor, etc.) follow the same
//!    rules when editing falcon.
//! 2. Per-feature AGENTS.md inside a target Flutter app — one file at the root
//!    of each detected feature directory, telling agents how to operate within
//!    that feature (lint preset, test entry points, falcon commands to run).

pub mod features;
pub mod render;
pub mod skills;

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// Top-level result of `falcon x agents init`.
#[derive(Debug, Default)]
pub struct InitReport {
    pub root_written: Option<PathBuf>,
    pub feature_files: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
}

/// Run the agents init flow against `path`.
///
/// - `path` must be an existing directory: either a Flutter/Dart project
///   (`pubspec.yaml` or `lib/`) or the falcon repo itself.
/// - Writes `<path>/AGENTS.md`; for a Flutter project it also discovers
///   feature dirs and writes one AGENTS.md per feature.
/// - `force = true` overwrites; otherwise existing files are skipped.
pub fn run_init(path: &Path, force: bool) -> Result<InitReport> {
    let mut report = InitReport::default();

    if !path.is_dir() {
        anyhow::bail!(
            "{} is not an existing directory; pass the project root",
            path.display()
        );
    }

    let is_flutter = path.join("pubspec.yaml").is_file() || path.join("lib").is_dir();
    if !is_flutter && !is_falcon_repo(path) {
        anyhow::bail!(
            "no pubspec.yaml or lib/ found in {}; `falcon x agents init` writes AGENTS.md \
             for Flutter/Dart projects",
            path.display()
        );
    }

    let root_md = path.join("AGENTS.md");
    let root_content = if is_flutter {
        render::render_root_flutter_agents_md(path)
    } else {
        render::render_root_falcon_agents_md()
    };
    if write_if_allowed(&root_md, &root_content, force)? {
        report.root_written = Some(root_md);
    } else {
        report.skipped.push(root_md);
    }

    if is_flutter {
        let features = features::discover_features(path);
        for feat in features {
            let target = feat.dir.join("AGENTS.md");
            let content = render::render_feature_agents_md(&feat, path);
            if write_if_allowed(&target, &content, force)? {
                report.feature_files.push(target);
            } else {
                report.skipped.push(target);
            }
        }
    }

    Ok(report)
}

/// True when `path` is the falcon repo itself, the only non-Flutter project
/// whose AGENTS.md this command knows how to write.
fn is_falcon_repo(path: &Path) -> bool {
    std::fs::read_to_string(path.join("Cargo.toml"))
        .map(|manifest| manifest.contains("name = \"falcon-flutter\""))
        .unwrap_or(false)
}

fn write_if_allowed(target: &Path, content: &str, force: bool) -> Result<bool> {
    if target.exists() && !force {
        return Ok(false);
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating parent dir for {}", target.display()))?;
    }
    std::fs::write(target, content).with_context(|| format!("writing {}", target.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn writes_root_agents_for_falcon_repo() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"falcon-flutter\"\n",
        )
        .unwrap();
        let report = run_init(dir.path(), false).unwrap();
        assert!(report.root_written.is_some());
        assert!(report.feature_files.is_empty());
        let content = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
        assert!(content.contains("cargo test"));
    }

    #[test]
    fn refuses_unrelated_non_flutter_repo() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("README.md"), "hi").unwrap();
        let err = run_init(dir.path(), false).unwrap_err().to_string();
        assert!(err.contains("no pubspec.yaml"), "{err}");
        assert!(!dir.path().join("AGENTS.md").exists());
    }

    #[test]
    fn refuses_missing_path_without_creating_it() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("not-there");
        let err = run_init(&missing, false).unwrap_err().to_string();
        assert!(err.contains("not an existing directory"), "{err}");
        assert!(!missing.exists());
    }

    #[test]
    fn feature_commands_are_relative_to_project_root() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("pubspec.yaml"), "name: demo_app\n").unwrap();
        fs::create_dir_all(root.join("lib/features/auth")).unwrap();
        fs::write(root.join("lib/features/auth/login.dart"), "// auth").unwrap();

        run_init(root, false).unwrap();
        let feature = fs::read_to_string(root.join("lib/features/auth/AGENTS.md")).unwrap();
        assert!(
            feature.contains("falcon x smells lib/features/auth"),
            "{feature}"
        );
        assert!(!feature.contains(&root.display().to_string()), "{feature}");
        let top = fs::read_to_string(root.join("AGENTS.md")).unwrap();
        assert!(top.contains("# AGENTS.md — demo_app"), "{top}");
    }

    #[test]
    fn writes_root_and_features_for_flutter_app() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("pubspec.yaml"), "name: demo\n").unwrap();
        fs::create_dir_all(root.join("lib/features/auth")).unwrap();
        fs::write(root.join("lib/features/auth/login.dart"), "// auth").unwrap();
        fs::create_dir_all(root.join("lib/features/profile")).unwrap();
        fs::write(root.join("lib/features/profile/profile.dart"), "// p").unwrap();

        let report = run_init(root, false).unwrap();
        assert!(report.root_written.is_some());
        assert_eq!(
            report.feature_files.len(),
            2,
            "got {:?}",
            report.feature_files
        );
    }

    #[test]
    fn does_not_overwrite_without_force() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("pubspec.yaml"), "name: demo\n").unwrap();
        fs::write(dir.path().join("AGENTS.md"), "EXISTING").unwrap();
        let report = run_init(dir.path(), false).unwrap();
        assert!(report.root_written.is_none());
        assert_eq!(report.skipped.len(), 1);
        let content = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
        assert_eq!(content, "EXISTING");
    }

    #[test]
    fn force_overwrites_existing() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("pubspec.yaml"), "name: demo\n").unwrap();
        fs::write(dir.path().join("AGENTS.md"), "EXISTING").unwrap();
        let report = run_init(dir.path(), true).unwrap();
        assert!(report.root_written.is_some());
        let content = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
        assert_ne!(content, "EXISTING");
    }
}
