//! Which state-management library a Flutter project uses.
//!
//! The pubspec is the authority: code patterns such as `ref.watch` or
//! `ChangeNotifier` are shared by several libraries (Riverpod and Refena both
//! have `ref.watch`), so they are only a fallback for projects whose pubspec
//! names no known library.

use std::collections::HashMap;
use std::path::Path;

/// Pub packages and the library each one means, in tie-break order.
pub const LIBRARIES: &[(&str, &str)] = &[
    ("flutter_riverpod", "Riverpod"),
    ("hooks_riverpod", "Riverpod"),
    ("riverpod", "Riverpod"),
    ("flutter_bloc", "BLoC"),
    ("bloc", "BLoC"),
    ("hydrated_bloc", "BLoC"),
    ("provider", "Provider"),
    ("get", "GetX"),
    ("mobx", "MobX"),
    ("flutter_mobx", "MobX"),
    ("refena_flutter", "Refena"),
    ("refena", "Refena"),
    ("flutter_redux", "Redux"),
    ("redux", "Redux"),
    ("async_redux", "Redux"),
    ("signals", "Signals"),
    ("signals_flutter", "Signals"),
    ("states_rebuilder", "states_rebuilder"),
    ("stacked", "Stacked"),
];

/// Code patterns per library, used when the pubspec is inconclusive.
const CODE_PATTERNS: &[(&str, &[&str])] = &[
    ("BLoC", &["BlocProvider", "extends Bloc", "extends Cubit"]),
    (
        "Riverpod",
        &["ref.watch", "ref.read", "ConsumerWidget", "ProviderScope"],
    ),
    ("Provider", &["Provider.of", "ChangeNotifier"]),
    ("GetX", &["GetxController", "Get.find"]),
    ("MobX", &["@observable", "Observer("]),
    ("Refena", &["RefenaScope", "ReduxNotifier"]),
    ("setState", &["setState("]),
];

/// Count the code-pattern hits on one source line into `counts`.
pub fn count_line(line: &str, counts: &mut HashMap<String, usize>) {
    for (library, patterns) in CODE_PATTERNS {
        if patterns.iter().any(|p| line.contains(p)) {
            *counts.entry(library.to_string()).or_default() += 1;
        }
    }
}

/// Libraries named under `dependencies:` of the pubspec at `root`, or, when it
/// names none, of the package pubspecs below it (a monorepo root). Each
/// library appears once, in [`LIBRARIES`] order.
pub fn declared_libraries(root: &Path) -> Vec<&'static str> {
    let own = libraries_in(&root.join("pubspec.yaml"));
    if !own.is_empty() {
        return own;
    }
    let mut found = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .max_depth(4)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_ignored_dir(e))
        .filter_map(|e| e.ok())
        .filter(|e| e.depth() > 1 && e.file_name() == "pubspec.yaml")
    {
        found.extend(libraries_in(entry.path()));
    }
    let mut out = Vec::new();
    for (_, library) in LIBRARIES {
        if found.contains(library) && !out.contains(library) {
            out.push(*library);
        }
    }
    out
}

/// Tool output, VCS data, tests and example apps say nothing about the
/// project's own choice of library.
fn is_ignored_dir(entry: &walkdir::DirEntry) -> bool {
    entry.file_type().is_dir()
        && entry.file_name().to_str().is_some_and(|n| {
            n.starts_with('.')
                || matches!(n, "build" | "example" | "examples")
                || crate::paths::TEST_DIRS.contains(&n)
        })
}

fn libraries_in(pubspec: &Path) -> Vec<&'static str> {
    let Ok(text) = std::fs::read_to_string(pubspec) else {
        return Vec::new();
    };
    let Ok(yaml) = serde_yaml::from_str::<serde_yaml::Value>(&text) else {
        return Vec::new();
    };
    let Some(deps) = yaml.get("dependencies").and_then(|d| d.as_mapping()) else {
        return Vec::new();
    };
    let names: Vec<&str> = deps.keys().filter_map(|k| k.as_str()).collect();
    let mut out = Vec::new();
    for (package, library) in LIBRARIES {
        if names.contains(package) && !out.contains(library) {
            out.push(*library);
        }
    }
    out
}

/// The project's state-management library: the declared one when the pubspec
/// names exactly one; the declared one with the most code-pattern hits when it
/// names several; otherwise the code pattern seen most often.
pub fn pick(declared: &[&str], counts: &HashMap<String, usize>) -> Option<String> {
    let hits = |library: &str| counts.get(library).copied().unwrap_or(0);
    if !declared.is_empty() {
        // `max_by_key` keeps the last maximum; reverse so ties go to the
        // earlier (higher-priority) library.
        return declared
            .iter()
            .rev()
            .max_by_key(|library| hits(library))
            .map(|library| library.to_string());
    }
    counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(library, _)| library.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, body: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    #[test]
    fn dependencies_name_the_library() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "pubspec.yaml",
            "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n  refena_flutter: 3.5.0\ndev_dependencies:\n  flutter_riverpod: any\n",
        );
        assert_eq!(declared_libraries(tmp.path()), vec!["Refena"]);
    }

    #[test]
    fn monorepo_root_reads_package_pubspecs() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "pubspec.yaml", "name: workspace\n");
        write(
            tmp.path(),
            "packages/app/pubspec.yaml",
            "name: app\ndependencies:\n  flutter_bloc: ^8.0.0\n",
        );
        write(
            tmp.path(),
            "packages/app/example/pubspec.yaml",
            "name: ex\ndependencies:\n  get: any\n",
        );
        assert_eq!(declared_libraries(tmp.path()), vec!["BLoC"]);
    }

    #[test]
    fn several_declared_libraries_are_ranked_by_code_hits() {
        let counts = HashMap::from([("Provider".to_string(), 2), ("BLoC".to_string(), 9)]);
        assert_eq!(
            pick(&["BLoC", "Provider"], &counts).as_deref(),
            Some("BLoC")
        );
        assert_eq!(
            pick(&["Riverpod", "Provider"], &HashMap::new()).as_deref(),
            Some("Riverpod")
        );
    }

    #[test]
    fn code_patterns_decide_without_a_declared_library() {
        let mut counts = HashMap::new();
        count_line("final x = ref.watch(provider);", &mut counts);
        assert_eq!(pick(&[], &counts).as_deref(), Some("Riverpod"));
        assert_eq!(pick(&["Refena"], &counts).as_deref(), Some("Refena"));
    }
}
