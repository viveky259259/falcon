//! Parsing `dart analyze --format=json` output.

use super::*;

// ---------------------------------------------------------------------------
// Internal serde shapes. `dart analyze --format=json` has shifted shape across
// SDK versions; we tolerate both the per-file/per-line NDJSON form and the
// newer combined-JSON form. Unknown fields are ignored.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub(super) struct RawLocation {
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    range: Option<RawRange>,
    #[serde(default)]
    line: Option<usize>,
    #[serde(default)]
    column: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RawRange {
    #[serde(default)]
    start: Option<RawPos>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RawPos {
    #[serde(default)]
    line: Option<usize>,
    #[serde(default, rename = "column")]
    col: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RawDiagnostic {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    severity: Option<String>,
    #[serde(default, rename = "problemMessage")]
    problem_message: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    location: Option<RawLocation>,
    // Legacy / alternate field names that some Dart SDKs emit.
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    line: Option<usize>,
    #[serde(default)]
    column: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RawEnvelope {
    #[serde(default)]
    diagnostics: Vec<RawDiagnostic>,
}

pub(super) fn raw_to_diag(raw: RawDiagnostic) -> Option<AnalyzerDiagnostic> {
    // Resolve file path from any of the supported shapes.
    let file_str = raw
        .location
        .as_ref()
        .and_then(|l| l.file.clone())
        .or(raw.file.clone())?;

    // Resolve line/column from any of the supported shapes.
    let (line, column) = if let Some(loc) = &raw.location {
        if let Some(range) = &loc.range {
            if let Some(start) = &range.start {
                (start.line.unwrap_or(0), start.col.unwrap_or(0))
            } else {
                (loc.line.unwrap_or(0), loc.column.unwrap_or(0))
            }
        } else {
            (loc.line.unwrap_or(0), loc.column.unwrap_or(0))
        }
    } else {
        (raw.line.unwrap_or(0), raw.column.unwrap_or(0))
    };

    let message = raw.problem_message.or(raw.message).unwrap_or_default();
    let code = raw.code.unwrap_or_default();
    let severity = raw.severity.unwrap_or_else(|| "INFO".to_string());

    Some(AnalyzerDiagnostic {
        file: PathBuf::from(file_str),
        line,
        column,
        code,
        severity,
        message,
    })
}

/// Parse a JSON blob from `dart analyze --format=json`. Public for testability.
///
/// Tolerates two shapes:
/// - A single combined JSON document (object with `diagnostics`, or an array
///   of diagnostics).
/// - NDJSON, where each non-empty line is either an envelope with
///   `diagnostics` or a bare diagnostic object.
pub fn parse_dart_analyze_json(blob: &str) -> Result<Vec<AnalyzerDiagnostic>> {
    let trimmed = blob.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    // First, try to parse the entire blob as one JSON value.
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(diags) = diagnostics_from_value(&value) {
            return Ok(diags);
        }
    }

    // Fall back to line-by-line NDJSON parsing.
    let mut out = Vec::new();
    for (idx, line) in blob.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<serde_json::Value>(line) {
            Ok(value) => {
                if let Some(mut diags) = diagnostics_from_value(&value) {
                    out.append(&mut diags);
                }
            }
            Err(e) => {
                log::debug!(
                    "analyzer_bridge: skipping line {} (parse error): {}",
                    idx + 1,
                    e
                );
            }
        }
    }

    Ok(out)
}

/// Extract diagnostics from an already-parsed JSON value.
/// Returns `Some(_)` only if the value matched a known shape (envelope,
/// array of diagnostics, or bare diagnostic), even if the resulting Vec is
/// empty. Returns `None` if the shape is entirely unrecognized so callers
/// can fall back to line-by-line parsing.
pub(super) fn diagnostics_from_value(value: &serde_json::Value) -> Option<Vec<AnalyzerDiagnostic>> {
    // Envelope form: { "diagnostics": [...] }
    if let Some(obj) = value.as_object() {
        if let Some(diags) = obj.get("diagnostics") {
            if let Ok(env) =
                serde_json::from_value::<RawEnvelope>(serde_json::Value::Object(obj.clone()))
            {
                return Some(
                    env.diagnostics
                        .into_iter()
                        .filter_map(raw_to_diag)
                        .collect(),
                );
            }
            // The "diagnostics" key existed but didn't parse as an envelope;
            // try interpreting it as a raw list of diagnostics.
            if let Some(arr) = diags.as_array() {
                return Some(
                    arr.iter()
                        .filter_map(|v| serde_json::from_value::<RawDiagnostic>(v.clone()).ok())
                        .filter_map(raw_to_diag)
                        .collect(),
                );
            }
        }
        // Bare single-diagnostic object.
        if obj.contains_key("code") || obj.contains_key("location") {
            if let Ok(raw) = serde_json::from_value::<RawDiagnostic>(value.clone()) {
                return Some(raw_to_diag(raw).into_iter().collect());
            }
        }
        return None;
    }

    // Top-level array of diagnostics.
    if let Some(arr) = value.as_array() {
        return Some(
            arr.iter()
                .filter_map(|v| serde_json::from_value::<RawDiagnostic>(v.clone()).ok())
                .filter_map(raw_to_diag)
                .collect(),
        );
    }

    None
}

pub(super) fn normalize_diagnostic_paths(
    project_root: &Path,
    diagnostics: &mut [AnalyzerDiagnostic],
) {
    for diagnostic in diagnostics {
        if diagnostic.file.is_relative() {
            diagnostic.file = project_root.join(&diagnostic.file);
        }
    }
}
