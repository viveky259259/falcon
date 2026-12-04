//! Confine filesystem paths in API requests to the server's root directory.
//!
//! Without this, any client that holds the token could analyze any directory
//! the server process can read. Requested paths are resolved (relative paths
//! against the root), canonicalized so `..` and symlinks cannot escape, and
//! rejected unless they stay inside the root. Missing and outside paths get
//! the same error, so the API cannot be used to probe which paths exist.

use std::path::{Path, PathBuf};

/// The one error returned for any path that is missing or outside the root.
pub const OUTSIDE_ROOT: &str = "path must be an existing directory inside the API root";

/// Canonicalize the server root once at startup.
pub fn canonical_root(root: &Path) -> anyhow::Result<PathBuf> {
    let canonical = root
        .canonicalize()
        .map_err(|e| anyhow::anyhow!("API root {} is not usable: {e}", root.display()))?;
    if !canonical.is_dir() {
        anyhow::bail!("API root {} is not a directory", root.display());
    }
    Ok(canonical)
}

/// Resolve `requested` inside `root` (already canonical). Returns `None` when
/// the path does not exist, is not a directory, or resolves outside the root.
pub fn confine(root: &Path, requested: &str) -> Option<String> {
    let candidate = Path::new(requested);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };
    let canonical = joined.canonicalize().ok()?;
    (canonical.starts_with(root) && canonical.is_dir())
        .then(|| canonical.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("root/app/lib")).unwrap();
        std::fs::create_dir_all(dir.path().join("outside")).unwrap();
        let root = canonical_root(&dir.path().join("root")).unwrap();
        (dir, root)
    }

    #[test]
    fn paths_inside_the_root_resolve() {
        let (_dir, root) = setup();
        assert!(confine(&root, "app").is_some());
        assert!(confine(&root, ".").is_some());
        let absolute = root.join("app/lib").to_string_lossy().into_owned();
        assert!(confine(&root, &absolute).is_some());
    }

    #[test]
    fn traversal_and_outside_paths_are_rejected() {
        let (dir, root) = setup();
        assert!(confine(&root, "..").is_none());
        assert!(confine(&root, "app/../../outside").is_none());
        let outside = dir.path().join("outside").to_string_lossy().into_owned();
        assert!(confine(&root, &outside).is_none());
        assert!(confine(&root, "/").is_none());
    }

    #[test]
    fn missing_paths_and_files_are_rejected() {
        let (_dir, root) = setup();
        assert!(confine(&root, "no-such-dir").is_none());
        std::fs::write(root.join("app/file.dart"), "").unwrap();
        assert!(confine(&root, "app/file.dart").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_cannot_escape_the_root() {
        let (dir, root) = setup();
        std::os::unix::fs::symlink(dir.path().join("outside"), root.join("escape")).unwrap();
        assert!(confine(&root, "escape").is_none());
    }
}
