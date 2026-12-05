//! Detection and loading of JSON-based localization setups (slang and
//! easy_localization), so projects that don't use ARB files can still be
//! checked for key coverage against their base locale.

use super::{extract_placeholders, ArbFile, ArbValue};
use anyhow::Result;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// A JSON localization format this audit can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonFormat {
    Slang,
    EasyLocalization,
}

impl fmt::Display for JsonFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonFormat::Slang => write!(f, "slang JSON"),
            JsonFormat::EasyLocalization => write!(f, "easy_localization JSON"),
        }
    }
}

/// What was found when looking for a JSON localization setup.
#[derive(Debug)]
pub(super) enum Detection {
    /// No JSON localization setup was found.
    None,
    /// A setup was found, but not in a form this audit can read.
    Unsupported { format: String, detail: String },
    /// JSON translation files that can be compared.
    Json(JsonSetup),
}

#[derive(Debug)]
pub(super) struct JsonSetup {
    pub format: JsonFormat,
    pub base_locale: String,
    pub files: Vec<PathBuf>,
}

const SKIP_DIRS: &[&str] = &["build", "node_modules", "Pods", "ephemeral"];
const PLURAL_FORMS: &[&str] = &["zero", "one", "two", "few", "many", "other"];
const EASY_L10N_DIRS: &[&str] = &[
    "assets/translations",
    "assets/langs",
    "assets/lang",
    "assets/locales",
];

/// Look for a slang or easy_localization setup under `root`.
pub(super) fn detect(root: &Path) -> Detection {
    let deps = pubspec_dependencies(root);
    let has_slang = deps.contains("slang") || deps.contains("slang_flutter");
    if let Some(found) = detect_slang(root, has_slang) {
        return found;
    }
    if deps.contains("easy_localization") {
        return detect_easy_localization(root);
    }
    Detection::None
}

fn detect_slang(root: &Path, has_slang: bool) -> Option<Detection> {
    let config = SlangConfig::read(root);
    let base_locale = config.base_locale.clone().unwrap_or_else(|| "en".into());
    let setup = |files: Vec<PathBuf>| {
        Detection::Json(JsonSetup {
            format: JsonFormat::Slang,
            base_locale: base_locale.clone(),
            files,
        })
    };

    if has_slang {
        if let Some(dir) = &config.input_directory {
            let pattern = config.input_file_pattern.as_deref().unwrap_or(".i18n.json");
            let files = translation_files(&root.join(dir), true, |name| name.ends_with(pattern));
            if !files.is_empty() && pattern.ends_with(".json") {
                return Some(setup(files));
            }
        }
    }
    let files = translation_files(root, true, |name| name.ends_with(".i18n.json"));
    if !files.is_empty() {
        return Some(setup(files));
    }
    if !has_slang {
        return None;
    }
    let files = translation_files(&root.join("assets/i18n"), false, |n| n.ends_with(".json"));
    if !files.is_empty() {
        return Some(setup(files));
    }
    let other = translation_files(root, true, |name| {
        [".i18n.yaml", ".i18n.yml", ".i18n.csv"]
            .iter()
            .any(|ext| name.ends_with(ext))
    });
    let detail = if other.is_empty() {
        "slang is a dependency in pubspec.yaml, but no JSON translation files were found \
         (looked for *.i18n.json and assets/i18n/*.json)"
            .to_string()
    } else {
        format!(
            "found {} slang YAML/CSV translation file(s); only slang JSON is supported so far",
            other.len()
        )
    };
    Some(Detection::Unsupported {
        format: "slang".into(),
        detail,
    })
}

fn detect_easy_localization(root: &Path) -> Detection {
    for dir in EASY_L10N_DIRS {
        let files = translation_files(&root.join(dir), false, |n| n.ends_with(".json"));
        if !files.is_empty() {
            return Detection::Json(JsonSetup {
                format: JsonFormat::EasyLocalization,
                base_locale: "en".into(),
                files,
            });
        }
    }
    Detection::Unsupported {
        format: "easy_localization".into(),
        detail: "easy_localization is a dependency in pubspec.yaml, but no JSON files were \
                 found under assets/translations; CSV, YAML and XML loaders aren't supported yet"
            .into(),
    }
}

/// Dependency names declared in `root/pubspec.yaml` (regular and dev).
fn pubspec_dependencies(root: &Path) -> BTreeSet<String> {
    let Ok(content) = fs::read_to_string(root.join("pubspec.yaml")) else {
        return BTreeSet::new();
    };
    let Ok(yaml) = serde_yaml::from_str::<serde_yaml::Value>(&content) else {
        return BTreeSet::new();
    };
    ["dependencies", "dev_dependencies"]
        .iter()
        .filter_map(|section| yaml.get(*section)?.as_mapping())
        .flat_map(|map| map.keys().filter_map(|k| k.as_str().map(str::to_string)))
        .collect()
}

/// The slang options this audit needs, read from build.yaml or slang.yaml.
#[derive(Debug, Default)]
struct SlangConfig {
    base_locale: Option<String>,
    input_directory: Option<String>,
    input_file_pattern: Option<String>,
}

impl SlangConfig {
    fn read(root: &Path) -> Self {
        let mut config = SlangConfig::default();
        for file in ["slang.yaml", "build.yaml"] {
            let Ok(content) = fs::read_to_string(root.join(file)) else {
                continue;
            };
            for line in content.lines() {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                let value = value.split(" #").next().unwrap_or("").trim();
                let value = value.trim_matches(|c| c == '"' || c == '\'');
                if value.is_empty() {
                    continue;
                }
                let slot = match key.trim() {
                    "base_locale" => &mut config.base_locale,
                    "input_directory" => &mut config.input_directory,
                    "input_file_pattern" => &mut config.input_file_pattern,
                    _ => continue,
                };
                slot.get_or_insert_with(|| value.to_string());
            }
        }
        config
    }
}

/// Translation files under `dir` whose names match, skipping build output,
/// hidden directories and slang's `_missing_translations` style reports.
fn translation_files(dir: &Path, recursive: bool, matches: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let walker = WalkDir::new(dir).max_depth(if recursive { usize::MAX } else { 1 });
    let mut files: Vec<PathBuf> = walker
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            e.depth() == 0
                || !(e.file_type().is_dir()
                    && (name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref())))
        })
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            let name = e.file_name().to_string_lossy();
            !name.starts_with('_') && matches(&name)
        })
        .map(|e| e.into_path())
        .collect();
    files.sort();
    files
}

/// Parse the setup's files into one entry per locale, merging namespaces.
pub(super) fn load(setup: &JsonSetup) -> Vec<ArbFile> {
    let mut parsed = Vec::new();
    for path in &setup.files {
        match parse_json_file(path) {
            Ok(keys) => {
                let (namespace, locale) = split_file_name(path);
                let locale = locale.unwrap_or_else(|| setup.base_locale.clone());
                parsed.push((namespace, locale, path.clone(), keys));
            }
            Err(e) => log::warn!("Failed to parse {}: {}", path.display(), e),
        }
    }
    let namespaces: BTreeSet<_> = parsed.iter().map(|(ns, ..)| ns.clone()).collect();
    let prefix_keys = namespaces.len() > 1;

    let mut by_locale: BTreeMap<String, ArbFile> = BTreeMap::new();
    for (namespace, locale, path, keys) in parsed {
        let entry = by_locale.entry(locale.clone()).or_insert_with(|| ArbFile {
            locale,
            path,
            keys: HashMap::new(),
        });
        for (key, value) in keys {
            let key = match (&namespace, prefix_keys) {
                (Some(ns), true) => format!("{ns}.{key}"),
                _ => key,
            };
            entry.keys.insert(key, value);
        }
    }
    by_locale.into_values().collect()
}

/// Pick the base-locale file: an exact match, then a regional variant
/// (`en-US` for `en`), then the first locale.
pub(super) fn template_index(files: &[ArbFile], base_locale: &str) -> Option<usize> {
    let regional = format!("{base_locale}-");
    files
        .iter()
        .position(|f| f.locale == base_locale)
        .or_else(|| files.iter().position(|f| f.locale.starts_with(&regional)))
        .or(if files.is_empty() { None } else { Some(0) })
}

fn parse_json_file(path: &Path) -> Result<HashMap<String, ArbValue>> {
    let content = fs::read_to_string(path)?;
    let json: Value = serde_json::from_str(&content)?;
    let mut keys = HashMap::new();
    if let Some(obj) = json.as_object() {
        flatten_object("", obj, &mut keys);
    }
    Ok(keys)
}

/// Flatten nested JSON into dotted keys. Plural and context groups become a
/// single key, since locales legitimately use different plural forms.
fn flatten_object(prefix: &str, obj: &Map<String, Value>, out: &mut HashMap<String, ArbValue>) {
    for (raw_key, value) in obj {
        if raw_key.starts_with('@') {
            continue;
        }
        let Some((name, collapse)) = strip_modifiers(raw_key) else {
            continue;
        };
        let key = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}.{name}")
        };
        match value {
            Value::Object(child) if collapse || is_plural_group(child) => {
                insert_leaf(out, key, collect_strings(value));
            }
            Value::Object(child) => flatten_object(&key, child, out),
            Value::String(s) => insert_leaf(out, key, vec![s.clone()]),
            Value::Array(_) => insert_leaf(out, key, collect_strings(value)),
            Value::Null => {}
            other => insert_leaf(out, key, vec![other.to_string()]),
        }
    }
}

fn insert_leaf(out: &mut HashMap<String, ArbValue>, key: String, texts: Vec<String>) {
    let mut placeholders: Vec<String> =
        texts.iter().flat_map(|t| extract_placeholders(t)).collect();
    placeholders.sort();
    placeholders.dedup();
    let text = texts.join(" | ");
    out.insert(key, ArbValue { text, placeholders });
}

fn collect_strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) => vec![s.clone()],
        Value::Array(items) => items.iter().flat_map(collect_strings).collect(),
        Value::Object(map) => map.values().flat_map(collect_strings).collect(),
        _ => Vec::new(),
    }
}

/// Strip slang key modifiers such as `count(plural)` or
/// `greet(context=Gender)`, reporting whether the group should collapse.
/// Returns `None` for keys marked `ignoreMissing`, which slang exempts from
/// missing-translation checks.
fn strip_modifiers(key: &str) -> Option<(&str, bool)> {
    let Some(open) = key.find('(').filter(|_| key.ends_with(')')) else {
        return Some((key, false));
    };
    let modifiers: Vec<&str> = key[open + 1..key.len() - 1]
        .split(',')
        .map(str::trim)
        .collect();
    if modifiers.contains(&"ignoreMissing") {
        return None;
    }
    let collapse = modifiers
        .iter()
        .any(|m| matches!(*m, "plural" | "cardinal" | "ordinal") || m.starts_with("context"));
    Some((&key[..open], collapse))
}

fn is_plural_group(obj: &Map<String, Value>) -> bool {
    !obj.is_empty()
        && obj
            .iter()
            .all(|(k, v)| PLURAL_FORMS.contains(&k.as_str()) && v.is_string())
}

/// Split `strings_de.i18n.json` into (`strings`, `de`) and `pt-BR.json`
/// into (none, `pt-BR`). A name with no locale belongs to the base locale.
fn split_file_name(path: &Path) -> (Option<String>, Option<String>) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let stem = name.strip_suffix(".json").unwrap_or(&name);
    let stem = stem.strip_suffix(".i18n").unwrap_or(stem);
    if looks_like_locale(stem) {
        return (None, Some(normalize_locale(stem)));
    }
    for (i, _) in stem.match_indices('_') {
        let (namespace, rest) = (&stem[..i], &stem[i + 1..]);
        if looks_like_locale(rest) {
            return (Some(namespace.to_string()), Some(normalize_locale(rest)));
        }
    }
    (Some(stem.to_string()), None)
}

/// A BCP 47 style tag: `en`, `fil`, `pt-BR`, `es-419`, `sr-Cyrl`, `zh-Hant-TW`.
fn looks_like_locale(s: &str) -> bool {
    let parts: Vec<&str> = s.split(['-', '_']).collect();
    let language = parts[0];
    let is_subtag = |p: &&str| {
        let mut chars = p.chars();
        match p.len() {
            2 => p.chars().all(|c| c.is_ascii_uppercase()),
            3 => p.chars().all(|c| c.is_ascii_digit()),
            4 => {
                chars.next().is_some_and(|c| c.is_ascii_uppercase())
                    && chars.all(|c| c.is_ascii_lowercase())
            }
            _ => false,
        }
    };
    (2..=3).contains(&language.len())
        && language.chars().all(|c| c.is_ascii_lowercase())
        && parts.len() <= 3
        && parts[1..].iter().all(is_subtag)
}

fn normalize_locale(s: &str) -> String {
    s.replace('_', "-")
}

#[cfg(test)]
#[path = "json_formats_tests.rs"]
mod tests;
