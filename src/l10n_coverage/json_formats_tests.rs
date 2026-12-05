use super::*;
use tempfile::TempDir;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn pubspec(root: &Path, deps: &[&str]) {
    let deps: String = deps.iter().map(|d| format!("  {d}: any\n")).collect();
    write(
        root,
        "pubspec.yaml",
        &format!("name: app\ndependencies:\n{deps}"),
    );
}

fn setup_of(detection: Detection) -> JsonSetup {
    match detection {
        Detection::Json(setup) => setup,
        other => panic!("expected a JSON setup, got {other:?}"),
    }
}

#[test]
fn split_file_name_handles_slang_and_easy_localization_names() {
    let split = |name: &str| split_file_name(Path::new(name));
    assert_eq!(split("en.json"), (None, Some("en".into())));
    assert_eq!(split("pt-BR.json"), (None, Some("pt-BR".into())));
    assert_eq!(split("sr-Cyrl.json"), (None, Some("sr-Cyrl".into())));
    assert_eq!(split("en_US.json"), (None, Some("en-US".into())));
    assert_eq!(split("strings.i18n.json"), (Some("strings".into()), None));
    assert_eq!(
        split("strings_de.i18n.json"),
        (Some("strings".into()), Some("de".into()))
    );
    assert_eq!(
        split("my_strings_zh_Hant.i18n.json"),
        (Some("my_strings".into()), Some("zh-Hant".into()))
    );
}

#[test]
fn flatten_nests_keys_and_collapses_plural_groups() {
    let json: Value = serde_json::from_str(
        r#"{
            "@@locale": "en",
            "title": "Hi",
            "general": {"accept": "Accept", "files": {"count": "{n} files"}},
            "apples": {"one": "One apple", "other": "{n} apples"},
            "greet(context=Gender)": {"male": "Hi {name}", "female": "Hi {name}"},
            "items(plural, param=n)": {"one": "1", "other": "{n}"},
            "list": ["a", "b"],
            "words(ignoreMissing, ignoreGpt)": {"nouns": ["cat"]}
        }"#,
    )
    .unwrap();
    let mut keys = HashMap::new();
    flatten_object("", json.as_object().unwrap(), &mut keys);
    let mut names: Vec<_> = keys.keys().cloned().collect();
    names.sort();
    assert_eq!(
        names,
        [
            "apples",
            "general.accept",
            "general.files.count",
            "greet",
            "items",
            "list",
            "title"
        ]
    );
    assert_eq!(keys["general.files.count"].placeholders, ["n"]);
    assert_eq!(keys["greet"].placeholders, ["name"]);
}

#[test]
fn detects_slang_from_build_yaml_input_directory() {
    let dir = TempDir::new().unwrap();
    pubspec(dir.path(), &["slang", "slang_flutter"]);
    write(
        dir.path(),
        "build.yaml",
        "targets:\n  $default:\n    builders:\n      slang_build_runner:\n        options:\n          \
         base_locale: de\n          input_directory: res/i18n\n          input_file_pattern: .json\n",
    );
    write(dir.path(), "res/i18n/de.json", r#"{"a": "A"}"#);
    write(dir.path(), "res/i18n/en.json", r#"{"a": "A"}"#);
    write(dir.path(), "res/i18n/_missing_translations_en.json", "{}");
    let setup = setup_of(detect(dir.path()));
    assert_eq!(setup.format, JsonFormat::Slang);
    assert_eq!(setup.base_locale, "de");
    assert_eq!(setup.files.len(), 2);
}

#[test]
fn detects_slang_i18n_json_without_dependency() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "lib/i18n/strings.i18n.json", r#"{"a": "A"}"#);
    write(dir.path(), "lib/i18n/strings_fr.i18n.json", r#"{"a": "A"}"#);
    write(
        dir.path(),
        "build/stale/strings_xx.i18n.json",
        r#"{"a": "A"}"#,
    );
    let setup = setup_of(detect(dir.path()));
    assert_eq!(setup.format, JsonFormat::Slang);
    assert_eq!(setup.files.len(), 2);

    let files = load(&setup);
    let locales: Vec<_> = files.iter().map(|f| f.locale.as_str()).collect();
    assert_eq!(locales, ["en", "fr"]);
}

#[test]
fn assets_i18n_json_needs_a_slang_dependency() {
    let dir = TempDir::new().unwrap();
    pubspec(dir.path(), &["provider"]);
    write(dir.path(), "assets/i18n/en.json", r#"{"a": "A"}"#);
    assert!(matches!(detect(dir.path()), Detection::None));
}

#[test]
fn slang_yaml_files_are_reported_as_unsupported() {
    let dir = TempDir::new().unwrap();
    pubspec(dir.path(), &["slang"]);
    write(dir.path(), "lib/i18n/strings.i18n.yaml", "a: A\n");
    match detect(dir.path()) {
        Detection::Unsupported { format, detail } => {
            assert_eq!(format, "slang");
            assert!(detail.contains("YAML/CSV"), "{detail}");
        }
        other => panic!("expected unsupported, got {other:?}"),
    }
}

#[test]
fn detects_easy_localization_translations() {
    let dir = TempDir::new().unwrap();
    pubspec(dir.path(), &["easy_localization"]);
    write(
        dir.path(),
        "assets/translations/en-US.json",
        r#"{"a": "A"}"#,
    );
    write(
        dir.path(),
        "assets/translations/fr-FR.json",
        r#"{"a": "A"}"#,
    );
    let setup = setup_of(detect(dir.path()));
    assert_eq!(setup.format, JsonFormat::EasyLocalization);
    let files = load(&setup);
    assert_eq!(template_index(&files, &setup.base_locale), Some(0));
    assert_eq!(files[0].locale, "en-US");
}

#[test]
fn easy_localization_without_json_is_unsupported() {
    let dir = TempDir::new().unwrap();
    pubspec(dir.path(), &["easy_localization"]);
    write(dir.path(), "assets/translations/en.csv", "key,en\na,A\n");
    match detect(dir.path()) {
        Detection::Unsupported { format, .. } => assert_eq!(format, "easy_localization"),
        other => panic!("expected unsupported, got {other:?}"),
    }
}

#[test]
fn slang_namespaces_are_prefixed_when_there_are_several() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "i18n/widgets.i18n.json", r#"{"ok": "OK"}"#);
    write(dir.path(), "i18n/dialogs.i18n.json", r#"{"ok": "OK"}"#);
    let files = load(&setup_of(detect(dir.path())));
    assert_eq!(files.len(), 1);
    let mut keys: Vec<_> = files[0].keys.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["dialogs.ok", "widgets.ok"]);
}
