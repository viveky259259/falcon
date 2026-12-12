//! Where Falcon keeps a project's data: `<project>/.falcon-data/`.
//!
//! Everything Falcon learns or produces about a project lives with that
//! project, so one Falcon (CLI, MCP server or LSP) can serve many projects
//! and none of them depends on a Falcon process remembering anything: a new
//! process, another agent session or a teammate finds it all in the folder.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

mod outputs;
mod prune;
mod running_app;

pub use outputs::*;
pub use prune::*;
pub use running_app::*;

/// The data folder's name inside a project.
pub const DATA_DIR: &str = ".falcon-data";

/// Files Falcon may rewrite at any time; the data folder's own
/// `.gitignore` keeps them out of version control.
const VOLATILE: &[&str] = &["cache/", "runtime/", "outputs/"];

const README: &str = "# .falcon-data\n\n\
Falcon's data for this project. Falcon keeps nothing about a project anywhere else, \
so any Falcon process (CLI, MCP server, LSP) or agent session can pick up from here.\n\n\
| Path | What |\n|---|---|\n\
| `sessions/` | Recorded MCP sessions (`falcon x session report .` renders one) |\n\
| `runtime/app.json` | The app a Falcon server is running for this project, so other processes can attach |\n\
| `cache/` | Caches (lint results); safe to delete |\n\
| `outputs/<kind>/` | Screenshots, journeys, verify evidence and reports, newest kept per kind; `outputs/index.jsonl` lists them (`falcon x outputs list`) |\n\
| `project-graph.json` | The project graph from the last `falcon check` |\n\
| `history.json`, `*-history.json` | Score, perf and fix history for trends |\n\n\
`cache/`, `runtime/` and `outputs/` are ignored by the `.gitignore` here. Commit the rest if your team \
wants shared history, or ignore the whole folder.\n";

/// The project root for `start` (a file or folder): the nearest ancestor,
/// `start` included, that holds a `pubspec.yaml`.
pub fn project_root(start: &Path) -> Option<PathBuf> {
    // Start from the nearest part of the path that exists (a file being
    // created may not yet), as a folder, resolved like the filesystem does.
    let mut dir = start.to_path_buf();
    while !dir.exists() {
        if !dir.pop() {
            return None;
        }
    }
    if dir.is_file() {
        dir.pop();
    }
    let dir = dir.canonicalize().unwrap_or(dir);
    dir.ancestors()
        .find(|d| d.join("pubspec.yaml").is_file())
        .map(Path::to_path_buf)
}

/// `<project>/.falcon-data`.
pub fn data_dir(project: &Path) -> PathBuf {
    project.join(DATA_DIR)
}

/// Create the data folder (and `sub` inside it) if needed, with a README
/// and a `.gitignore` for the volatile parts. Returns `<data>/<sub>`.
pub fn ensure(project: &Path, sub: &str) -> io::Result<PathBuf> {
    let data = data_dir(project);
    let target = data.join(sub);
    std::fs::create_dir_all(&target)?;
    let readme = data.join("README.md");
    if !readme.exists() {
        std::fs::write(readme, README)?;
    }
    // Keep the user's entries; add any of ours that are missing (a newer
    // Falcon may ignore more folders than the one that wrote the file).
    let ignore = data.join(".gitignore");
    // Bytes, not text: a file that isn't UTF-8 is kept as it is.
    let existing = match std::fs::read(&ignore) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let lines = String::from_utf8_lossy(&existing);
    let missing: Vec<&str> = VOLATILE
        .iter()
        .copied()
        .filter(|entry| !lines.lines().any(|l| l.trim() == *entry))
        .collect();
    if !missing.is_empty() {
        let mut bytes = existing;
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice((missing.join("\n") + "\n").as_bytes());
        std::fs::write(ignore, bytes)?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests;
