//! Pruning Falcon's own outputs down to each kind's limit.

use super::*;

/// What [`prune_kind`] did.
#[derive(Debug, Default)]
pub struct Pruned {
    pub removed: usize,
    /// Outputs that could not be deleted, with why.
    pub failed: Vec<(PathBuf, String)>,
}

/// Delete all but the newest `keep` of Falcon's own outputs of `kind`.
pub fn prune_kind(project: &Path, kind: &str, keep: usize) -> Pruned {
    match lock_outputs(project) {
        Ok(_lock) => prune_kind_except(project, kind, keep, None, false),
        Err(e) => Pruned {
            removed: 0,
            failed: vec![(outputs_dir(project), format!("could not lock outputs: {e}"))],
        },
    }
}

/// The exclusive lock, across processes, that recording and pruning take.
pub(super) fn lock_outputs(project: &Path) -> io::Result<std::fs::File> {
    let dir = ensure(project, "outputs")?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("index.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Prune only what the index says Falcon placed itself (`managed`), directly
/// in `outputs/<kind>/`, oldest first. Never the `protect`ed path, nor
/// anything that contains it or another output a caller placed explicitly.
pub(super) fn prune_kind_except(
    project: &Path,
    kind: &str,
    keep: usize,
    protect: Option<&Path>,
    protect_takes_slot: bool,
) -> Pruned {
    let mut result = Pruned::default();
    let dir = outputs_dir(project).join(kind);
    // Pins live in the index: if it can't be written, a pin may be missing,
    // so prune nothing.
    let index_file = outputs_dir(project).join("index.jsonl");
    match std::fs::OpenOptions::new().append(true).open(&index_file) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return result,
        Err(e) => {
            result.failed.push((
                index_file,
                format!("index not writable, nothing pruned: {e}"),
            ));
            return result;
        }
    }
    let index = match read_index_strict(project) {
        Ok(index) => index,
        Err(why) => {
            result.failed.push((index_file, why));
            return result;
        }
    };
    let explicit: Vec<PathBuf> = index
        .iter()
        .filter(|r| !r.managed)
        .map(|r| project.join(&r.path))
        .collect();
    let holds = |pins: &[PathBuf], p: &Path| pins.iter().any(|q| same_file(p, q) || inside(q, p));
    // The protected output takes a slot only if, like any candidate, it
    // could be pruned later: in this kind's folder and holding no pin.
    let protect_takes_slot = protect_takes_slot
        && protect.is_some_and(|p| p.parent() == Some(dir.as_path()) && !holds(&explicit, p));
    let pinned: Vec<PathBuf> = explicit
        .iter()
        .cloned()
        .chain(protect.map(Path::to_path_buf))
        .collect();
    let holds_pinned = |p: &Path| holds(&pinned, p);
    let managed: Vec<&OutputRecord> = index
        .iter()
        .filter(|r| r.managed && r.kind == kind)
        .collect();
    let mut candidates: Vec<PathBuf> = Vec::new();
    for r in &managed {
        let p = project.join(&r.path);
        if candidates.contains(&p) || p.parent() != Some(dir.as_path()) || !p.exists() {
            continue;
        }
        // Prune it only while it holds exactly what its latest record saw:
        // anything added or changed since was put there by someone else,
        // whether or not that was recorded (an index write may have failed).
        let latest = managed.iter().rev().find(|o| o.path == r.path).unwrap_or(r);
        let unchanged = latest.contents.is_some() && latest.contents == fingerprint(&p);
        if unchanged && !holds_pinned(&p) {
            candidates.push(p);
        }
    }
    // Index order is age order.
    let excess = candidates
        .len()
        .saturating_sub(keep.saturating_sub(usize::from(protect_takes_slot)));
    for old in candidates.into_iter().take(excess) {
        let gone = if old.is_dir() {
            std::fs::remove_dir_all(&old)
        } else {
            std::fs::remove_file(&old)
        };
        match gone {
            Ok(()) => result.removed += 1,
            Err(e) => result.failed.push((old, e.to_string())),
        }
    }
    result
}

/// Every entry under `path` (itself included) as `relative|size|mtime_ns`,
/// sorted. `None` if anything can't be read or is a link (never followed).
pub(super) fn fingerprint(path: &Path) -> Option<Vec<String>> {
    fn walk(root: &Path, path: &Path, out: &mut Vec<String>) -> Option<()> {
        let meta = std::fs::symlink_metadata(path).ok()?;
        // Falcon never puts links in its outputs: one there was added by
        // someone, so the output can't be confirmed as Falcon's and is kept.
        if meta.file_type().is_symlink() {
            return None;
        }
        let mtime = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        let rel = path.strip_prefix(root).ok()?.display().to_string();
        out.push(format!("{rel}|{}|{mtime}", meta.len()));
        if meta.is_dir() {
            for entry in std::fs::read_dir(path).ok()? {
                walk(root, &entry.ok()?.path(), out)?;
            }
        }
        Some(())
    }
    let mut out = Vec::new();
    walk(path, path, &mut out)?;
    out.sort();
    Some(out)
}

/// Whether `path` lies inside the folder `dir`.
pub(super) fn inside(path: &Path, dir: &Path) -> bool {
    let (p, d) = (resolved_or_given(path), resolved_or_given(dir));
    p != d && p.starts_with(d)
}

pub(super) fn same_file(a: &Path, b: &Path) -> bool {
    resolved_or_given(a) == resolved_or_given(b)
}
