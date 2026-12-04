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

/// True when `path` sits in a `test/` directory below `root`.
///
/// Only the part of `path` under `root` is matched, so a project that itself
/// lives inside a folder named `test` (for example `/home/me/test/my_app`) is
/// still scanned instead of having every file skipped.
pub fn in_test_dir(root: &Path, path: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    format!("/{}", slash(rel)).contains("/test/")
}

pub fn has_package_config(root: &Path) -> bool {
    root.join(".dart_tool")
        .join("package_config.json")
        .is_file()
}

#[cfg(test)]
mod tests {
    use super::{has_package_config, in_test_dir, slash};
    use std::path::Path;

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
}
