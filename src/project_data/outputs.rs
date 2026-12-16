//! Output paths and the output index: `outputs/index.jsonl`.

use super::*;

/// Kinds of output and how many of each are kept (older ones are pruned
/// when a new one is recorded).
pub const OUTPUT_KINDS: &[(&str, usize)] = &[
    ("screenshots", 200),
    ("journeys", 30),
    ("verify", 30),
    ("reports", 50),
];

/// One output Falcon produced for a project, as listed in `outputs/index.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputRecord {
    pub kind: String,
    /// Relative to the project.
    pub path: String,
    pub created_unix: u64,
    /// What produced it, e.g. `mcp:screenshot` or `cli:check`.
    pub tool: String,
    /// Falcon chose the path (via [`output_path`]), so it may prune it.
    /// Outputs written where a caller asked are never pruned.
    #[serde(default)]
    pub managed: bool,
    /// For a managed output, what it held when recorded (see
    /// [`fingerprint`]). It is pruned only while it still holds exactly
    /// that, so nothing added or changed later is ever deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contents: Option<Vec<String>>,
}

pub(super) fn outputs_dir(project: &Path) -> PathBuf {
    data_dir(project).join("outputs")
}

/// `YYYYMMDD-HHMMSS-mmm` in UTC, sortable and safe in file names.
pub(super) fn stamp(now: std::time::SystemTime) -> String {
    let d = now
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = d.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}-{:03}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60,
        d.subsec_millis()
    )
}

pub(super) fn safe_label(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('-');
    if cleaned.is_empty() {
        "output".to_string()
    } else {
        cleaned.chars().take(60).collect()
    }
}

/// A new path for an output of `kind` in `project`:
/// `.falcon-data/outputs/<kind>/<timestamp>-<label>[.<ext>]`. The parent
/// folder is created; the path itself is not (some tools want a new folder).
pub fn output_path(project: &Path, kind: &str, label: &str, ext: &str) -> io::Result<PathBuf> {
    let dir = ensure(project, &format!("outputs/{kind}"))?;
    let name = format!(
        "{}-{}",
        stamp(std::time::SystemTime::now()),
        safe_label(label)
    );
    Ok(if ext.is_empty() {
        dir.join(name)
    } else {
        dir.join(format!("{name}.{ext}"))
    })
}

/// Add `path` to `outputs/index.jsonl` and prune `kind` to its limit.
/// `managed` says Falcon chose the path; only such outputs are ever pruned.
/// If the record can't be written, nothing is pruned and the error returned:
/// a missing record could be a missing pin.
pub fn record_output(
    project: &Path,
    kind: &str,
    path: &Path,
    tool: &str,
    managed: bool,
) -> io::Result<()> {
    let keep = OUTPUT_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(50, |(_, n)| *n);
    record_output_keeping(project, kind, path, tool, managed, keep)
}

/// [`record_output`], pruning `kind` to `keep`.
pub(super) fn record_output_keeping(
    project: &Path,
    kind: &str,
    path: &Path,
    tool: &str,
    managed: bool,
    keep: usize,
) -> io::Result<()> {
    let rel = path
        .strip_prefix(project)
        .unwrap_or(path)
        .display()
        .to_string();
    let record = OutputRecord {
        kind: kind.to_string(),
        path: rel,
        created_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        tool: tool.to_string(),
        managed,
        contents: if managed { fingerprint(path) } else { None },
    };
    // A new managed output takes a slot only if it could itself be pruned
    // later (its contents confirmed); an explicit pin, or an output that
    // can't be confirmed, doesn't push out an older one.
    let takes_slot = record.contents.is_some();
    let index = outputs_dir(project).join("index.jsonl");
    let line = serde_json::to_string(&record).map_err(io::Error::other)?;
    // Recording and pruning are one step under the outputs lock, so a prune
    // never runs between reading the index and a pin landing in it.
    let _lock = lock_outputs(project)?;
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&index)?;
        // A failed write may have left part of a line: start on a new one,
        // so this record never merges into it. (The fragment stays, and
        // stops pruning until it's removed: it may have been a pin.)
        let lead = if ends_mid_line(&index)? { "\n" } else { "" };
        // One write per record, so concurrent appends don't interleave.
        f.write_all(format!("{lead}{line}\n").as_bytes())?;
    }
    prune_kind_except(project, kind, keep, Some(path), takes_slot);
    Ok(())
}

/// Record `path` in the output index of the project it belongs to, if it
/// lies inside that project's `.falcon-data`. Paths elsewhere are the
/// caller's own and are left out of the index (nothing prunes them).
pub fn record_output_at(path: &Path, kind: &str, tool: &str, managed: bool) -> io::Result<()> {
    // project_root is canonical, so compare (and record) the path resolved
    // the same way; a relative path would otherwise never match.
    let resolved = resolve_folder(path)?;
    // The project is found from the folder, not by following a final link.
    match resolved.parent().and_then(project_root) {
        Some(root) if resolved.starts_with(data_dir(&root)) => {
            record_output(&root, kind, &resolved, tool, managed)
        }
        _ => Ok(()),
    }
}

/// `path` with its folder made canonical but its last part kept as given:
/// a symlink the caller chose stays that symlink, not where it points.
///
/// Always absolute: folders that don't exist yet are appended to their
/// nearest existing (canonical) ancestor, so a new path inside
/// `.falcon-data` is still recognised and pinned.
/// Fails if that can't be done (no current directory, an unreadable
/// ancestor): callers pinning a path must then not write to it.
pub(super) fn resolve_folder(path: &Path) -> io::Result<PathBuf> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let (Some(name), Some(parent)) = (abs.file_name(), abs.parent()) else {
        return Ok(abs);
    };
    let mut base = parent.to_path_buf();
    let mut missing = Vec::new();
    while !base.exists() {
        match base.file_name() {
            Some(part) => missing.push(part.to_os_string()),
            None => break,
        }
        if !base.pop() {
            break;
        }
    }
    let mut out = base.canonicalize()?;
    out.extend(missing.iter().rev());
    out.push(name);
    Ok(out)
}

/// [`resolve_folder`] for comparisons, where the path as given will do.
pub(super) fn resolved_or_given(path: &Path) -> PathBuf {
    resolve_folder(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Pin a path the caller chose, *before* anything is written there: once
/// this returns `Ok` no prune can delete it (or a Falcon folder holding it).
/// On `Err` the caller must not write, since the output would be unprotected.
/// Paths outside the project's `.falcon-data` need no pin.
pub fn pin_output_at(path: &Path, kind: &str, tool: &str) -> io::Result<()> {
    record_output_at(path, kind, tool, false)
}

/// Outputs that still exist, newest first, optionally of one kind.
pub fn list_outputs(project: &Path, kind: Option<&str>) -> Vec<OutputRecord> {
    let mut records: Vec<OutputRecord> = read_index(project)
        .into_iter()
        .filter(|r| kind.is_none_or(|k| r.kind == k))
        .filter(|r| project.join(&r.path).exists())
        .collect();
    records.reverse();
    records
}

pub(super) fn read_index(project: &Path) -> Vec<OutputRecord> {
    std::fs::read(outputs_dir(project).join("index.jsonl"))
        .map(|bytes| index_lines(&bytes).filter_map(|(_, r)| r.ok()).collect())
        .unwrap_or_default()
}

/// Each non-blank line of the index, decoded on its own (so a damaged line,
/// even one cut mid-character, doesn't hide the rest), with its number.
pub(super) fn index_lines(
    bytes: &[u8],
) -> impl Iterator<Item = (usize, Result<OutputRecord, ()>)> + '_ {
    bytes
        .split(|b| *b == b'\n')
        .enumerate()
        .filter(|(_, line)| !line.iter().all(u8::is_ascii_whitespace))
        .map(|(n, line)| {
            let record = std::str::from_utf8(line)
                .ok()
                .and_then(|l| serde_json::from_str(l).ok())
                .ok_or(());
            (n + 1, record)
        })
}

/// The index, or why it can't be trusted for pruning: any line that isn't
/// a whole record (a partial write, say) might have been a pin.
pub(super) fn read_index_strict(project: &Path) -> Result<Vec<OutputRecord>, String> {
    let file = outputs_dir(project).join("index.jsonl");
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    let mut records = Vec::new();
    for (n, record) in index_lines(&bytes) {
        match record {
            Ok(r) => records.push(r),
            Err(()) => {
                return Err(format!(
                    "line {n} of the index isn't a whole record (an interrupted write?); \
                     nothing pruned until it is fixed or removed"
                ))
            }
        }
    }
    Ok(records)
}

/// Whether `file` is non-empty and doesn't end with a newline.
pub(super) fn ends_mid_line(file: &Path) -> io::Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = match std::fs::File::open(file) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if f.metadata()?.len() == 0 {
        return Ok(false);
    }
    f.seek(SeekFrom::End(-1))?;
    let mut last = [0u8; 1];
    f.read_exact(&mut last)?;
    Ok(last[0] != b'\n')
}
