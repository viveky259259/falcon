use crate::config::Severity;
use crate::reporters::Issue;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Detect unused l10n/localization keys.
/// Scans ARB files for keys and checks if they're referenced in Dart code.
pub fn detect_unused_l10n(root: &Path, exclude: &[glob::Pattern]) -> Vec<Issue> {
    let mut issues = Vec::new();

    let arb_files = find_arb_files(root);
    if arb_files.is_empty() {
        return issues;
    }

    let all_l10n_keys = collect_l10n_keys(&arb_files);
    if all_l10n_keys.is_empty() {
        return issues;
    }

    let used_identifiers = collect_dart_identifiers(root, exclude);

    for (key, arb_file) in &all_l10n_keys {
        if key.starts_with('@') || key.starts_with("@@") {
            continue;
        }
        if !used_identifiers.contains(key.as_str()) {
            issues.push(Issue {
                rule: "unused-l10n-key".to_string(),
                message: format!(
                    "Localization key '{}' is defined but not used in any Dart file.",
                    key
                ),
                severity: Severity::Info,
                file: arb_file.clone(),
                line: 1,
                column: 1,
            });
        }
    }

    issues
}

/// Tool output directories: `.dart_tool/flutter_gen` holds the synthetic
/// gen-l10n package and `build/` holds copies, both of which would make every
/// key look used.
fn is_tool_output_dir(entry: &walkdir::DirEntry) -> bool {
    entry.depth() > 0
        && entry.file_type().is_dir()
        && matches!(
            entry.file_name().to_str(),
            Some(".dart_tool" | "build" | ".git" | "Pods" | ".symlinks")
        )
}

/// Stem of the gen-l10n output file (`output-localization-file` in
/// `l10n.yaml`, default `app_localizations.dart`).
fn generated_l10n_stem(root: &Path) -> String {
    std::fs::read_to_string(root.join("l10n.yaml"))
        .ok()
        .and_then(|text| serde_yaml::from_str::<serde_yaml::Value>(&text).ok())
        .and_then(|yaml| {
            yaml.get("output-localization-file")
                .and_then(|v| v.as_str())
                .map(|s| s.trim_end_matches(".dart").to_string())
        })
        .unwrap_or_else(|| "app_localizations".to_string())
}

/// gen-l10n writes `<stem>.dart` plus one `<stem>_<locale>.dart` per locale;
/// they declare a getter for every key, so they must not count as usages.
fn is_generated_l10n_file(path: &Path, stem: &str) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let Some(base) = name.strip_suffix(".dart") else {
        return false;
    };
    base == stem || base.starts_with(&format!("{stem}_"))
}

fn find_arb_files(root: &Path) -> Vec<PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !is_tool_output_dir(e))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "arb"))
        .map(|e| e.path().to_path_buf())
        .collect()
}

fn collect_l10n_keys(arb_files: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut keys = Vec::new();
    let mut seen = HashSet::new();

    for file in arb_files {
        let contents = match std::fs::read_to_string(file) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let json: serde_json::Value = match serde_json::from_str(&contents) {
            Ok(v) => v,
            Err(_) => continue,
        };

        if let Some(map) = json.as_object() {
            for key in map.keys() {
                if !key.starts_with('@') && !key.starts_with("@@") && seen.insert(key.clone()) {
                    keys.push((key.clone(), file.clone()));
                }
            }
        }
    }

    keys
}

fn collect_dart_identifiers(root: &Path, exclude: &[glob::Pattern]) -> HashSet<String> {
    let mut identifiers = HashSet::new();
    let generated_stem = generated_l10n_stem(root);

    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !is_tool_output_dir(e))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .filter(|e| !is_generated_l10n_file(e.path(), &generated_stem))
        .filter(|e| {
            let rel = e.path().strip_prefix(root).unwrap_or(e.path());
            !exclude.iter().any(|p| p.matches_path(rel))
        })
    {
        if let Ok(source) = std::fs::read_to_string(entry.path()) {
            for word in source.split(|c: char| !c.is_alphanumeric() && c != '_') {
                if !word.is_empty() {
                    identifiers.insert(word.to_string());
                }
            }
        }
    }

    identifiers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, contents: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }

    fn unused_keys(root: &Path) -> Vec<String> {
        let mut keys: Vec<String> = detect_unused_l10n(root, &[])
            .into_iter()
            .map(|i| i.message)
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn generated_gen_l10n_output_does_not_count_as_usage() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            &root.join("lib/l10n/app_en.arb"),
            r#"{"@@locale": "en", "hello": "Hi", "unusedKey": "x"}"#,
        );
        // gen-l10n output in the source tree (Flutter's current default) ...
        write(
            &root.join("lib/l10n/app_localizations.dart"),
            "abstract class AppLocalizations { String get hello; String get unusedKey; }",
        );
        write(
            &root.join("lib/l10n/app_localizations_en.dart"),
            "class AppLocalizationsEn { String get hello => 'Hi'; String get unusedKey => 'x'; }",
        );
        // ... and in the legacy synthetic package.
        write(
            &root.join(".dart_tool/flutter_gen/gen_l10n/app_localizations.dart"),
            "String get unusedKey;",
        );
        write(
            &root.join("lib/main.dart"),
            "final s = AppLocalizations.of(context)!.hello;",
        );

        let keys = unused_keys(root);
        assert_eq!(keys.len(), 1, "{keys:?}");
        assert!(keys[0].contains("'unusedKey'"), "{keys:?}");
    }

    #[test]
    fn custom_output_localization_file_is_respected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            &root.join("l10n.yaml"),
            "arb-dir: lib/l10n\noutput-localization-file: strings.dart\n",
        );
        write(&root.join("lib/l10n/app_en.arb"), r#"{"title": "T"}"#);
        write(&root.join("lib/l10n/strings.dart"), "String get title;");
        write(
            &root.join("lib/l10n/strings_en.dart"),
            "String get title => 'T';",
        );

        let keys = unused_keys(root);
        assert_eq!(keys.len(), 1, "{keys:?}");
        assert!(keys[0].contains("'title'"));
    }
}
