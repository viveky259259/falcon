use super::*;

/// Find all ARB files in a Flutter project
pub(super) fn find_arb_files(path: &Path) -> Result<Vec<PathBuf>> {
    let mut arb_files = Vec::new();

    for entry in WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        if let Some(ext) = entry.path().extension() {
            if ext == "arb" {
                arb_files.push(entry.path().to_path_buf());
            }
        }
    }

    Ok(arb_files)
}

/// Parse an ARB file and extract locale, keys, and placeholders
pub(super) fn parse_arb_file(path: &Path) -> Result<ArbFile> {
    let content = fs::read_to_string(path)?;
    let json: Value = serde_json::from_str(&content)?;

    // Prefer the explicit "@@locale"; otherwise read it from the filename
    // (e.g. "app_en.arb" -> "en", "app_pt_BR.arb" -> "pt_BR").
    let filename = path.file_stem().unwrap_or_default().to_string_lossy();
    let locale = json
        .get("@@locale")
        .and_then(Value::as_str)
        .map(|l| l.replace('-', "_"))
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| locale_from_filename(&filename));

    let mut keys = HashMap::new();

    if let Some(obj) = json.as_object() {
        for (key, value) in obj.iter() {
            // Skip metadata keys (starting with @)
            if key.starts_with('@') {
                continue;
            }

            let text = match value.as_str() {
                Some(s) => s.to_string(),
                None => continue,
            };

            let placeholders = extract_placeholders(&text);
            keys.insert(key.clone(), ArbValue { text, placeholders });
        }
    }

    Ok(ArbFile {
        locale,
        path: path.to_path_buf(),
        keys,
    })
}

/// Locale suffix of an ARB file stem: `app_en` -> `en`, `app_pt_BR` -> `pt_BR`,
/// `app_zh_Hant_TW` -> `zh_Hant_TW`. A stem without `_` is the `base` file.
pub(super) fn locale_from_filename(stem: &str) -> String {
    if !stem.contains('_') {
        return "base".to_string();
    }
    let parts: Vec<&str> = stem.split('_').collect();
    let is_language =
        |p: &str| (2..=3).contains(&p.len()) && p.chars().all(|c| c.is_ascii_lowercase());
    let is_script = |p: &str| {
        p.len() == 4
            && p.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && p.chars().skip(1).all(|c| c.is_ascii_lowercase())
    };
    let is_region = |p: &str| {
        (p.len() == 2 && p.chars().all(|c| c.is_ascii_uppercase()))
            || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
    };
    // Try the longest locale-shaped suffix: language[_Script][_REGION].
    for take in (1..=3.min(parts.len() - 1)).rev() {
        let tail = &parts[parts.len() - take..];
        let ok = is_language(tail[0])
            && match tail.len() {
                1 => true,
                2 => is_script(tail[1]) || is_region(tail[1]),
                _ => is_script(tail[1]) && is_region(tail[2]),
            };
        if ok {
            return tail.join("_");
        }
    }
    parts.last().copied().unwrap_or("unknown").to_string()
}

/// Placeholder names in an ARB message, sorted and de-duplicated.
///
/// Understands ICU `plural`/`select` arguments: in
/// `{count, plural, =0{none} other{{count} items}}` only `count` is a
/// placeholder; the branch texts are translated prose and are searched for
/// nested placeholders instead. `{{name}}` is read as `name`.
pub(super) fn extract_placeholders(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut placeholders = Vec::new();
    collect_placeholders(&chars, &mut placeholders);
    placeholders.sort();
    placeholders.dedup();
    placeholders
}

/// Index just past the `}` that closes the `{` at `open`, if any.
pub(super) fn matching_brace(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, &c) in chars.iter().enumerate().skip(open) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn collect_placeholders(chars: &[char], out: &mut Vec<String>) {
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '{' {
            i += 1;
            continue;
        }
        let Some(end) = matching_brace(chars, i) else {
            return; // unclosed brace: nothing more to read
        };
        let inner = &chars[i + 1..end - 1];
        if inner.len() >= 2 && inner[0] == '{' && inner[inner.len() - 1] == '}' {
            // {{name}}
            let name: String = inner[1..inner.len() - 1].iter().collect();
            if !name.trim().is_empty() && !name.contains(['{', '}', ',']) {
                out.push(name.trim().to_string());
            }
        } else {
            let name_end = inner
                .iter()
                .position(|&c| c == ',' || c == '{')
                .unwrap_or(inner.len());
            let name: String = inner[..name_end].iter().collect();
            if !name.trim().is_empty() {
                out.push(name.trim().to_string());
            }
            // ICU branches: {sub messages} after the argument name and type.
            let mut j = name_end;
            while j < inner.len() {
                if inner[j] == '{' {
                    match matching_brace(inner, j) {
                        Some(close) => {
                            collect_placeholders(&inner[j + 1..close - 1], out);
                            j = close;
                        }
                        None => break,
                    }
                } else {
                    j += 1;
                }
            }
        }
        i = end;
    }
}

/// Find all Dart files in a project
pub(super) fn find_dart_files(path: &Path) -> Result<Vec<PathBuf>> {
    let mut dart_files = Vec::new();

    for entry in WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        if let Some(ext) = entry.path().extension() {
            if ext == "dart" {
                dart_files.push(entry.path().to_path_buf());
            }
        }
    }

    Ok(dart_files)
}

/// Search Dart source files for l10n key usage
pub(super) fn find_used_keys(dart_files: &[PathBuf]) -> Result<HashSet<String>> {
    let mut used_keys = HashSet::new();

    for dart_file in dart_files {
        let content = match fs::read_to_string(dart_file) {
            Ok(c) => c,
            Err(_) => continue,
        };
        find_keys_in_content(&content, &mut used_keys);
    }

    Ok(used_keys)
}

/// Collect every identifier accessed with `.name`.
///
/// Generated localizations are read as members (`AppLocalizations.of(context)!.hello`,
/// `context.l10n.hello`, `l.itemCount(3)`), so any member access counts as a
/// use. This over-counts rather than reporting keys that are in use as unused.
pub(super) fn find_keys_in_content(content: &str, used_keys: &mut HashSet<String>) {
    let chars: Vec<char> = content.chars().collect();
    let len = chars.len();

    for i in 0..len {
        if chars[i] == '.' && i + 1 < len && (chars[i + 1].is_alphabetic() || chars[i + 1] == '_') {
            let mut key = String::new();
            let mut j = i + 1;
            while j < len && (chars[j].is_alphanumeric() || chars[j] == '_') {
                key.push(chars[j]);
                j += 1;
            }
            if !key.is_empty() && key != "l10n" && key != "of" {
                used_keys.insert(key);
            }
        }
    }
}

/// `template-arb-file` from the project's `l10n.yaml`, if set.
pub(super) fn configured_template_file(project: &Path) -> Option<String> {
    let config = fs::read_to_string(project.join("l10n.yaml")).ok()?;
    config.lines().find_map(|line| {
        let value = line.trim().strip_prefix("template-arb-file:")?;
        let value = value.split('#').next()?.trim().trim_matches(['"', '\'']);
        (!value.is_empty()).then(|| value.to_string())
    })
}

/// Determine the template (base) ARB file
pub(super) fn identify_template_file(arb_files: &[ArbFile]) -> Option<&ArbFile> {
    // Look for app_en.arb or similar patterns
    for arb in arb_files {
        if arb.locale == "en" || arb.locale == "base" {
            return Some(arb);
        }
    }

    // Fallback to first file
    arb_files.first()
}
