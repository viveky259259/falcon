use super::*;

#[test]
fn test_extract_placeholders() {
    let text = "Hello {name}, you have {count} messages";
    let placeholders = extract_placeholders(text);
    assert_eq!(placeholders.len(), 2);
    assert!(placeholders.contains(&"name".to_string()));
    assert!(placeholders.contains(&"count".to_string()));
}

#[test]
fn test_extract_placeholders_nested() {
    let text = "Value: {{nested}}";
    let placeholders = extract_placeholders(text);
    assert_eq!(placeholders.len(), 1);
    assert!(placeholders.contains(&"nested".to_string()));
}

#[test]
fn test_extract_placeholders_none() {
    let text = "Plain text without placeholders";
    let placeholders = extract_placeholders(text);
    assert_eq!(placeholders.len(), 0);
}

#[test]
fn test_parse_arb_file() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let arb_path = temp_dir.path().join("app_en.arb");

    let arb_content = r#"{
            "greeting": "Hello {name}",
            "farewell": "Goodbye",
            "@greeting": {
                "description": "Greeting message"
            }
        }"#;

    fs::write(&arb_path, arb_content)?;
    let arb = parse_arb_file(&arb_path)?;

    assert_eq!(arb.locale, "en");
    assert_eq!(arb.keys.len(), 2);
    assert!(arb.keys.contains_key("greeting"));
    assert!(arb.keys.contains_key("farewell"));

    let greeting = &arb.keys["greeting"];
    assert_eq!(greeting.placeholders.len(), 1);
    assert!(greeting.placeholders.contains(&"name".to_string()));

    Ok(())
}

#[test]
fn test_find_keys_in_content() {
    let content = r#"
            var localizations = AppLocalizations.of(context)?.greeting;
            String farewell = context.l10n.farewell;
            String title = S.of(context).title;
        "#;

    let mut used_keys = HashSet::new();
    find_keys_in_content(content, &mut used_keys);

    assert!(!used_keys.is_empty());
}

#[test]
fn test_l10n_severity_score() {
    assert_eq!(L10nSeverity::Info.score_deduction(), 2);
    assert_eq!(L10nSeverity::Warning.score_deduction(), 5);
    assert_eq!(L10nSeverity::Error.score_deduction(), 10);
}

#[test]
fn test_score_calculation() {
    let mut report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 10,
        locales: Vec::new(),
        unused_keys: Vec::new(),
        overall_coverage_pct: 100.0,
        score: 100,
        issues: Vec::new(),
    };

    // Add some errors
    for _ in 0..5 {
        report.issues.push(L10nIssue {
            severity: L10nSeverity::Error,
            category: "Missing".to_string(),
            locale: "fr".to_string(),
            key: "test".to_string(),
            detail: "test".to_string(),
            suggestion: "test".to_string(),
        });
    }

    let mut score = 100u32;
    for issue in &report.issues {
        score = score.saturating_sub(issue.severity.score_deduction());
    }

    assert_eq!(score, 50); // 100 - (5 * 10)
}

#[test]
fn test_html_report_generation() {
    let report = L10nCoverageReport {
        template_locale: "en".to_string(),
        template_key_count: 10,
        locales: vec![LocaleReport {
            locale: "fr".to_string(),
            file: PathBuf::from("app_fr.arb"),
            total_keys: 8,
            missing_keys: vec!["key1".to_string()],
            extra_keys: vec![],
            empty_values: vec![],
            placeholder_mismatches: vec![],
            coverage_pct: 80.0,
        }],
        unused_keys: vec!["unused1".to_string()],
        overall_coverage_pct: 80.0,
        score: 85,
        issues: vec![],
    };

    let html = generate_html_report(&report);
    assert!(html.contains("Localization Coverage Report"));
    assert!(html.contains("80.0%"));
    assert!(html.contains("85/100"));
    assert!(html.contains("app_fr.arb"));
}

#[test]
fn l10n_severity_symbol_returns_correct_icons() {
    assert_eq!(L10nSeverity::Info.symbol(), "ℹ");
    assert_eq!(L10nSeverity::Warning.symbol(), "⚠");
    assert_eq!(L10nSeverity::Error.symbol(), "✕");
}

#[test]
fn l10n_severity_color_name_returns_correct_colors() {
    assert_eq!(L10nSeverity::Info.color_name(), "cyan");
    assert_eq!(L10nSeverity::Warning.color_name(), "yellow");
    assert_eq!(L10nSeverity::Error.color_name(), "red");
}

#[test]
fn l10n_severity_ordering_info_lt_warning_lt_error() {
    assert!(L10nSeverity::Info < L10nSeverity::Warning);
    assert!(L10nSeverity::Warning < L10nSeverity::Error);
    assert!(L10nSeverity::Info < L10nSeverity::Error);
}

#[test]
fn find_arb_files_returns_only_arb_files() -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("app_en.arb"), r#"{"hello": "Hello"}"#)?;
    fs::write(dir.path().join("app_fr.arb"), r#"{"hello": "Bonjour"}"#)?;
    fs::write(dir.path().join("strings.json"), r#"{}"#)?;
    fs::write(dir.path().join("readme.txt"), "ignore me")?;

    let files = find_arb_files(dir.path())?;
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|p| p.extension().unwrap() == "arb"));
    Ok(())
}

#[test]
fn find_arb_files_empty_dir_returns_empty_vec() -> Result<()> {
    let dir = TempDir::new()?;
    let files = find_arb_files(dir.path())?;
    assert!(files.is_empty());
    Ok(())
}

#[test]
fn find_arb_files_nested_subdirs_are_found() -> Result<()> {
    let dir = TempDir::new()?;
    let sub = dir.path().join("lib").join("l10n");
    fs::create_dir_all(&sub)?;
    fs::write(sub.join("app_en.arb"), r#"{"k": "v"}"#)?;
    let files = find_arb_files(dir.path())?;
    assert_eq!(files.len(), 1);
    Ok(())
}

#[test]
fn parse_arb_file_skips_metadata_at_keys() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("app_en.arb");
    fs::write(
        &path,
        r#"{"title": "My App", "@title": {"description": "App title"}}"#,
    )?;
    let arb = parse_arb_file(&path)?;
    assert!(arb.keys.contains_key("title"));
    assert!(!arb.keys.contains_key("@title"));
    assert_eq!(arb.keys.len(), 1);
    Ok(())
}

#[test]
fn parse_arb_file_no_underscore_filename_yields_base_locale() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("strings.arb");
    fs::write(&path, r#"{"key": "value"}"#)?;
    let arb = parse_arb_file(&path)?;
    assert_eq!(arb.locale, "base");
    Ok(())
}

#[test]
fn parse_arb_file_invalid_json_returns_error() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("bad.arb");
    fs::write(&path, "not valid json {{{{").unwrap();
    assert!(parse_arb_file(&path).is_err());
}

#[test]
fn parse_arb_file_skips_non_string_values() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("app_de.arb");
    // "count" is a number — should be skipped; only "label" kept
    fs::write(&path, r#"{"label": "Etikett", "count": 42}"#)?;
    let arb = parse_arb_file(&path)?;
    assert!(arb.keys.contains_key("label"));
    assert!(!arb.keys.contains_key("count"));
    Ok(())
}

#[test]
fn parse_arb_file_extracts_locale_from_last_segment() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("my_app_messages_zh.arb");
    fs::write(&path, r#"{"hi": "你好"}"#)?;
    let arb = parse_arb_file(&path)?;
    assert_eq!(arb.locale, "zh");
    Ok(())
}

#[test]
fn extract_placeholders_single_returns_one() {
    let placeholders = extract_placeholders("Hello {world}");
    assert_eq!(placeholders, vec!["world".to_string()]);
}

#[test]
fn extract_placeholders_empty_braces_ignored() {
    // "{}" has no content — should not add an empty string
    let placeholders = extract_placeholders("Value: {}");
    assert!(!placeholders.contains(&"".to_string()));
}

#[test]
fn extract_placeholders_unclosed_brace_ignored() {
    let placeholders = extract_placeholders("Hello {name");
    assert!(placeholders.is_empty());
}

#[test]
fn extract_placeholders_plural_style_captured() {
    // Only the ICU argument is a placeholder; branch prose is not.
    let text = "{count, plural, one{item} other{items}}";
    assert_eq!(extract_placeholders(text), vec!["count".to_string()]);
}

#[test]
fn extract_placeholders_plural_branches_translated_do_not_mismatch() {
    let en = "{count, plural, =0{No items} other{{count} items by {user}}}";
    let de = "{count, plural, =0{Keine Elemente} other{{count} Elemente von {user}}}";
    assert_eq!(extract_placeholders(en), extract_placeholders(de));
    assert_eq!(
        extract_placeholders(en),
        vec!["count".to_string(), "user".to_string()]
    );
}

#[test]
fn extract_placeholders_select_nested() {
    let text = "{gender, select, male{He} female{She} other{They}} liked {item}";
    assert_eq!(
        extract_placeholders(text),
        vec!["gender".to_string(), "item".to_string()]
    );
}

#[test]
fn locale_from_filename_keeps_region_and_script() {
    assert_eq!(locale_from_filename("app_en"), "en");
    assert_eq!(locale_from_filename("app_pt_BR"), "pt_BR");
    assert_eq!(locale_from_filename("app_zh_Hant_TW"), "zh_Hant_TW");
    assert_eq!(locale_from_filename("app_es_419"), "es_419");
    assert_eq!(locale_from_filename("my_app_messages_zh"), "zh");
    assert_eq!(locale_from_filename("strings"), "base");
}

#[test]
fn parse_arb_file_prefers_at_at_locale() -> Result<()> {
    let dir = TempDir::new()?;
    let path = dir.path().join("intl_messages.arb");
    fs::write(&path, r#"{"@@locale": "pt-BR", "hi": "Oi"}"#)?;
    assert_eq!(parse_arb_file(&path)?.locale, "pt_BR");
    Ok(())
}

#[test]
fn find_keys_in_content_sees_common_access_styles() {
    let content = r#"
            Text(AppLocalizations.of(context)!.hello);
            Text(context.l10n.greeting('x'));
            final l = AppLocalizations.of(context)!;
            Text(l.itemCount(3));
        "#;
    let mut used = HashSet::new();
    find_keys_in_content(content, &mut used);
    for key in ["hello", "greeting", "itemCount"] {
        assert!(used.contains(key), "{key} missing from {used:?}");
    }
}

#[test]
fn analyze_uses_l10n_yaml_template_and_caps_coverage() -> Result<()> {
    let dir = TempDir::new()?;
    let l10n = dir.path().join("lib/l10n");
    fs::create_dir_all(&l10n)?;
    fs::write(
        dir.path().join("l10n.yaml"),
        "arb-dir: lib/l10n\ntemplate-arb-file: app_fr.arb\n",
    )?;
    fs::write(l10n.join("app_en.arb"), r#"{"a": "A", "b": "B", "c": "C"}"#)?;
    fs::write(l10n.join("app_fr.arb"), r#"{"a": "A"}"#)?;
    let report = analyze_l10n_coverage(dir.path())?;
    assert_eq!(report.template_locale, "fr");
    // en has a plus two extras: 100% of the template, not 300%.
    assert!(report.overall_coverage_pct <= 100.0);
    assert_eq!(report.overall_coverage_pct, 100.0);
    Ok(())
}

#[test]
fn analyze_rejects_missing_path() {
    let dir = TempDir::new().unwrap();
    let err = analyze_l10n_coverage(&dir.path().join("missing")).unwrap_err();
    assert!(err.to_string().contains("does not exist"));
}

#[test]
fn find_dart_files_returns_only_dart_files() -> Result<()> {
    let dir = TempDir::new()?;
    fs::write(dir.path().join("main.dart"), "void main() {}")?;
    fs::write(dir.path().join("widget.dart"), "class W {}")?;
    fs::write(dir.path().join("config.yaml"), "key: val")?;
    fs::write(dir.path().join("README.md"), "# readme")?;

    let files = find_dart_files(dir.path())?;
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|p| p.extension().unwrap() == "dart"));
    Ok(())
}

#[test]
fn find_dart_files_empty_dir_returns_empty_vec() -> Result<()> {
    let dir = TempDir::new()?;
    let files = find_dart_files(dir.path())?;
    assert!(files.is_empty());
    Ok(())
}

#[test]
fn find_dart_files_nested_dirs_discovered() -> Result<()> {
    let dir = TempDir::new()?;
    let nested = dir.path().join("lib").join("src");
    fs::create_dir_all(&nested)?;
    fs::write(nested.join("home.dart"), "class Home {}")?;
    let files = find_dart_files(dir.path())?;
    assert_eq!(files.len(), 1);
    Ok(())
}

#[test]
fn find_keys_in_content_finds_specific_l10n_keys() {
    // The matcher triggers when the char BEFORE '.' is '.', '?', or ')'.
    // "AppLocalizations.of(context)?.welcomeMessage" — the '?' before '.' matches.
    let content = "AppLocalizations.of(context)?.welcomeMessage;";
    let mut used = HashSet::new();
    find_keys_in_content(content, &mut used);
    assert!(
        used.contains("welcomeMessage"),
        "expected welcomeMessage, got: {:?}",
        used
    );
}

#[test]
fn find_keys_in_content_excludes_l10n_and_of_keywords() {
    let content = "AppLocalizations.of(context)?.greetUser;";
    let mut used = HashSet::new();
    find_keys_in_content(content, &mut used);
    assert!(!used.contains("l10n"), "l10n should be filtered");
    assert!(!used.contains("of"), "of should be filtered");
}

#[test]
fn find_keys_in_content_empty_string_no_keys() {
    let mut used = HashSet::new();
    find_keys_in_content("", &mut used);
    assert!(used.is_empty());
}

#[test]
fn find_used_keys_reads_dart_files_and_returns_keys() -> Result<()> {
    let dir = TempDir::new()?;
    let dart = dir.path().join("screen.dart");
    // Use "?.pageTitle" pattern so the '?' precedes the '.', triggering the matcher.
    fs::write(&dart, "AppLocalizations.of(context)?.pageTitle;")?;
    let paths = vec![dart];
    let keys = find_used_keys(&paths)?;
    assert!(
        keys.contains("pageTitle"),
        "expected pageTitle, got: {:?}",
        keys
    );
    Ok(())
}

#[test]
fn find_used_keys_unreadable_file_is_skipped() -> Result<()> {
    // Passing a path that doesn't exist; find_used_keys continues silently
    let paths = vec![PathBuf::from("/nonexistent/ghost.dart")];
    let keys = find_used_keys(&paths)?;
    assert!(keys.is_empty());
    Ok(())
}

#[test]
fn identify_template_file_picks_en_locale() -> Result<()> {
    let dir = TempDir::new()?;
    let en_path = dir.path().join("app_en.arb");
    let fr_path = dir.path().join("app_fr.arb");
    fs::write(&en_path, r#"{"k": "v"}"#)?;
    fs::write(&fr_path, r#"{"k": "w"}"#)?;

    let arbs = vec![parse_arb_file(&fr_path)?, parse_arb_file(&en_path)?];
    let template = identify_template_file(&arbs).expect("should find template");
    assert_eq!(template.locale, "en");
    Ok(())
}

#[test]
fn identify_template_file_falls_back_to_first_when_no_en() -> Result<()> {
    let dir = TempDir::new()?;
    let de_path = dir.path().join("app_de.arb");
    let fr_path = dir.path().join("app_fr.arb");
    fs::write(&de_path, r#"{"k": "v"}"#)?;
    fs::write(&fr_path, r#"{"k": "w"}"#)?;

    let arbs = vec![parse_arb_file(&de_path)?, parse_arb_file(&fr_path)?];
    let template = identify_template_file(&arbs).expect("should find template");
    assert_eq!(template.locale, "de");
    Ok(())
}

#[test]
fn identify_template_file_empty_list_returns_none() {
    let arbs: Vec<ArbFile> = vec![];
    assert!(identify_template_file(&arbs).is_none());
}
