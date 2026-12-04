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

pub fn has_package_config(root: &Path) -> bool {
    root.join(".dart_tool")
        .join("package_config.json")
        .is_file()
}

#[cfg(test)]
mod tests {
    use super::{has_package_config, is_vcs_dir, slash};
    use std::path::Path;

    #[test]
    fn slash_uses_forward_slashes() {
        let path = Path::new("lib").join("src").join("a.dart");
        assert_eq!(slash(&path), "lib/src/a.dart");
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
