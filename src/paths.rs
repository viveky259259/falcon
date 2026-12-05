use std::path::Path;

/// `path` as text with `/` separators on every OS.
///
/// Use it wherever path text is matched against patterns such as `"/test/"`,
/// `"/build/"` or `"lib/src/"`: on Windows `to_string_lossy` gives `\`
/// separators, which those patterns never match.
pub fn slash(path: &Path) -> String {
    let text = path.to_string_lossy();
    if std::path::MAIN_SEPARATOR == '\\' {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// Version-control folders. Falcon never analyzes them, and git rewrites
/// `.git` in the background (`git gc --auto` runs after a commit), so a walk
/// that enters it can hit files that vanish mid-walk.
const VCS_DIRS: [&str; 3] = [".git", ".hg", ".svn"];

/// For `WalkDir::filter_entry`: true for a version-control folder below the
/// walk's root, so the walk can skip it without reading it. The root itself
/// is never skipped.
pub fn is_vcs_dir(entry: &walkdir::DirEntry) -> bool {
    entry.depth() > 0
        && entry.file_type().is_dir()
        && entry
            .file_name()
            .to_str()
            .is_some_and(|name| VCS_DIRS.contains(&name))
}

/// True when `path` sits in a `test/` directory below `root`.
///
/// Only the part of `path` under `root` is matched, so a project that itself
/// lives inside a folder named `test` (for example `/home/me/test/my_app`) is
/// still scanned instead of having every file skipped.
pub fn in_test_dir(root: &Path, path: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    format!("/{}", slash(rel)).contains("/test/")
}

/// Fail with a clear message when `path` does not exist.
///
/// Walk-based audits otherwise see an empty tree and report a perfect score
/// for a typo'd path.
pub fn require_existing(path: &Path) -> anyhow::Result<()> {
    if !path.exists() {
        anyhow::bail!("path does not exist: {}", path.display());
    }
    Ok(())
}

/// Fail unless `path` is an existing directory (a project root).
pub fn require_dir(path: &Path) -> anyhow::Result<()> {
    require_existing(path)?;
    if !path.is_dir() {
        anyhow::bail!(
            "expected a project directory, got a file: {}",
            path.display()
        );
    }
    Ok(())
}

pub fn has_package_config(root: &Path) -> bool {
    root.join(".dart_tool")
        .join("package_config.json")
        .is_file()
}

#[cfg(test)]
mod tests {
    use super::{
        has_package_config, in_test_dir, is_vcs_dir, require_dir, require_existing, slash,
    };
    use std::path::Path;

    #[test]
    fn require_existing_rejects_missing_path() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("nope");
        let err = require_existing(&missing).unwrap_err().to_string();
        assert!(err.contains("does not exist"), "{err}");
        assert!(require_existing(root.path()).is_ok());
    }

    #[test]
    fn require_dir_rejects_files() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("a.dart");
        std::fs::write(&file, "").unwrap();
        let err = require_dir(&file).unwrap_err().to_string();
        assert!(err.contains("expected a project directory"), "{err}");
        assert!(require_dir(root.path()).is_ok());
    }

    #[test]
    fn slash_uses_forward_slashes() {
        let path = Path::new("lib").join("src").join("a.dart");
        assert_eq!(slash(&path), "lib/src/a.dart");
    }

    #[test]
    fn in_test_dir_ignores_the_root_folder_name() {
        let root = Path::new("/home/me/test/app");
        assert!(!in_test_dir(root, &root.join("lib").join("main.dart")));
        assert!(in_test_dir(root, &root.join("test").join("a_test.dart")));
        assert!(in_test_dir(
            root,
            &root.join("packages").join("x").join("test").join("b.dart")
        ));
    }
    use std::fs;

    #[test]
    fn detects_resolved_dart_project() {
        let root = tempfile::tempdir().unwrap();
        let dart_tool = root.path().join(".dart_tool");
        fs::create_dir_all(&dart_tool).unwrap();
        fs::write(dart_tool.join("package_config.json"), "{}").unwrap();

        assert!(has_package_config(root.path()));
    }

    #[test]
    fn missing_package_config_is_false() {
        let root = tempfile::tempdir().unwrap();

        assert!(!has_package_config(root.path()));
    }

    #[test]
    fn walks_skip_version_control_folders_below_the_root() {
        let root = tempfile::tempdir().unwrap();
        for dir in [".git/objects/42", ".hg", ".svn", "lib"] {
            fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        fs::write(root.path().join(".git/objects/42/a.dart"), "").unwrap();
        fs::write(root.path().join(".hg/b.dart"), "").unwrap();
        fs::write(root.path().join(".svn/c.dart"), "").unwrap();
        fs::write(root.path().join("lib/main.dart"), "").unwrap();
        // A file named .git (a worktree or submodule link) is not a folder.
        fs::write(root.path().join("lib/.git"), "gitdir: elsewhere").unwrap();

        let mut seen: Vec<String> = walkdir::WalkDir::new(root.path())
            .into_iter()
            .filter_entry(|e| !is_vcs_dir(e))
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().is_file())
            .map(|e| slash(e.path().strip_prefix(root.path()).unwrap()))
            .collect();
        seen.sort();
        assert_eq!(seen, ["lib/.git", "lib/main.dart"]);

        // Walking a .git folder itself still works.
        let inside = walkdir::WalkDir::new(root.path().join(".git"))
            .into_iter()
            .filter_entry(|e| !is_vcs_dir(e))
            .filter(|e| e.as_ref().unwrap().file_type().is_file())
            .count();
        assert_eq!(inside, 1);
    }
}
