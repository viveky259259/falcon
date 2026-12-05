pub mod certification;
pub mod cloud;
pub mod enterprise;
pub mod marketplace;
pub mod partner;

use std::path::Path;

/// Fail unless `path` is an existing directory.
///
/// The platform commands keep their state under `<path>/.falcon-data/` and
/// analyze the tree below `path`, so a typo must not silently create a new
/// directory or score an empty one.
pub fn require_dir(path: &Path) -> anyhow::Result<()> {
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }
    if !path.is_dir() {
        anyhow::bail!("Not a directory: {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::require_dir;

    #[test]
    fn require_dir_accepts_a_directory() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(require_dir(tmp.path()).is_ok());
    }

    #[test]
    fn require_dir_rejects_missing_path_and_files() {
        let tmp = tempfile::TempDir::new().unwrap();
        let missing = tmp.path().join("nope");
        let err = require_dir(&missing).unwrap_err().to_string();
        assert!(err.contains("does not exist"), "{err}");
        assert!(!missing.exists(), "must not create the directory");

        let file = tmp.path().join("a.dart");
        std::fs::write(&file, "x").unwrap();
        let err = require_dir(&file).unwrap_err().to_string();
        assert!(err.contains("Not a directory"), "{err}");
    }
}
