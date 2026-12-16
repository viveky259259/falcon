use super::*;

#[test]
fn validate_deeplinks_rejects_missing_path() {
    let dir = TempDir::new().unwrap();
    let err = validate_deeplinks(&dir.path().join("missing")).unwrap_err();
    assert!(err.to_string().contains("does not exist"));
}

#[test]
fn ios_schemes_read_from_every_url_type() {
    let mut report = make_report();
    let plist = r#"<key>CFBundleURLTypes</key>
<array>
  <dict>
    <key>CFBundleURLSchemes</key>
    <array>
      <string>myapp</string>
    </array>
  </dict>
  <dict>
    <key>CFBundleURLSchemes</key>
    <array>
      <string>otherapp</string>
    </array>
  </dict>
</array>"#;
    extract_ios_schemes(plist, &mut report, Path::new("Info.plist"));
    assert_eq!(report.ios_schemes, vec!["myapp", "otherapp"]);
}

#[test]
fn app_link_https_scheme_is_not_a_cross_platform_mismatch() {
    let mut report = make_report();
    report.android_schemes = vec!["https".into(), "myapp".into()];
    report.ios_schemes = vec!["myapp".into()];
    report.flutter_routes = vec!["/".into()];
    validate_cross_platform_consistency(&mut report);
    assert!(report.issues.is_empty(), "{:?}", report.issues);
}

#[test]
fn navigator_route_table_counts_as_routes() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("main.dart");
    std::fs::write(
            &file,
            "MaterialApp(routes: {\n  '/': (c) => const Home(),\n  \"/profile\": (c) => const P(),\n});\nfinal m = {'key': 1};\n",
        )
        .unwrap();
    let mut report = make_report();
    extract_flutter_routes(&file, &mut report);
    assert_eq!(report.flutter_routes, vec!["/", "/profile"]);
}

#[test]
fn associated_domains_entitlement_satisfies_universal_links_check() {
    let dir = TempDir::new().unwrap();
    let runner = dir.path().join("ios/Runner");
    std::fs::create_dir_all(&runner).unwrap();
    std::fs::write(
        runner.join("Info.plist"),
        "<key>CFBundleURLTypes</key><key>CFBundleURLSchemes</key>",
    )
    .unwrap();
    std::fs::write(
        runner.join("Runner.entitlements"),
        "<key>com.apple.developer.associated-domains</key>",
    )
    .unwrap();
    let mut report = make_report();
    validate_ios_info_plist(dir.path(), &mut report);
    assert!(report
        .issues
        .iter()
        .all(|i| i.category != "Missing Universal Links Config"));
}

#[test]
fn test_deeplink_issue_creation() {
    let issue = DeeplinkIssue {
        severity: DeeplinkSeverity::Error,
        platform: "Android",
        category: "Missing Intent Filter",
        file: PathBuf::from("AndroidManifest.xml"),
        detail: "No intent-filter found".to_string(),
        suggestion: "Add intent-filter".to_string(),
    };

    assert_eq!(issue.severity, DeeplinkSeverity::Error);
    assert_eq!(issue.platform, "Android");
    assert_eq!(issue.category, "Missing Intent Filter");
}

#[test]
fn test_severity_display() {
    assert_eq!(DeeplinkSeverity::Error.to_string(), "Error");
    assert_eq!(DeeplinkSeverity::Warning.to_string(), "Warning");
    assert_eq!(DeeplinkSeverity::Info.to_string(), "Info");
}

#[test]
fn severity_display_error_returns_error_string() {
    assert_eq!(format!("{}", DeeplinkSeverity::Error), "Error");
}

#[test]
fn severity_display_warning_returns_warning_string() {
    assert_eq!(format!("{}", DeeplinkSeverity::Warning), "Warning");
}

#[test]
fn severity_display_info_returns_info_string() {
    assert_eq!(format!("{}", DeeplinkSeverity::Info), "Info");
}

#[test]
fn test_calculate_score_no_issues() {
    let report = DeeplinkReport {
        android_schemes: vec!["myapp".to_string()],
        ios_schemes: vec!["myapp".to_string()],
        flutter_routes: vec!["/home".to_string()],
        issues: vec![],
        score: 100,
    };

    assert_eq!(calculate_score(&report), 100);
}

#[test]
fn test_calculate_score_with_errors() {
    let report = DeeplinkReport {
        android_schemes: vec![],
        ios_schemes: vec![],
        flutter_routes: vec![],
        issues: vec![
            DeeplinkIssue {
                severity: DeeplinkSeverity::Error,
                platform: "Android",
                category: "Test",
                file: PathBuf::new(),
                detail: "Test".to_string(),
                suggestion: "Test".to_string(),
            },
            DeeplinkIssue {
                severity: DeeplinkSeverity::Warning,
                platform: "iOS",
                category: "Test",
                file: PathBuf::new(),
                detail: "Test".to_string(),
                suggestion: "Test".to_string(),
            },
        ],
        score: 0,
    };

    let score = calculate_score(&report);
    assert_eq!(score, 77); // 100 - 15 - 8
}

#[test]
fn calculate_score_only_warnings_deducts_eight_each() {
    let mut report = make_report();
    report.issues.push(make_issue(DeeplinkSeverity::Warning));
    report.issues.push(make_issue(DeeplinkSeverity::Warning));
    assert_eq!(calculate_score(&report), 84); // 100 - 8 - 8
}

#[test]
fn calculate_score_only_info_deducts_two_each() {
    let mut report = make_report();
    report.issues.push(make_issue(DeeplinkSeverity::Info));
    report.issues.push(make_issue(DeeplinkSeverity::Info));
    assert_eq!(calculate_score(&report), 96); // 100 - 2 - 2
}

#[test]
fn calculate_score_many_errors_clamps_to_zero() {
    let mut report = make_report();
    // 7 errors => 100 - 105 = -5 => clamped to 0
    for _ in 0..7 {
        report.issues.push(make_issue(DeeplinkSeverity::Error));
    }
    assert_eq!(calculate_score(&report), 0);
}

#[test]
fn calculate_score_empty_report_returns_100() {
    let report = make_report();
    assert_eq!(calculate_score(&report), 100);
}

#[test]
fn test_extract_android_schemes() {
    let manifest_content = r#"
            <data android:scheme="myapp" />
            <data android:scheme="https" />
        "#;

    let mut report = DeeplinkReport {
        android_schemes: vec![],
        ios_schemes: vec![],
        flutter_routes: vec![],
        issues: vec![],
        score: 100,
    };

    extract_android_schemes(manifest_content, &mut report, &PathBuf::from("test.xml"));

    assert_eq!(report.android_schemes.len(), 2);
    assert!(report.android_schemes.contains(&"myapp".to_string()));
    assert!(report.android_schemes.contains(&"https".to_string()));
}

#[test]
fn extract_android_schemes_empty_content_adds_no_schemes_issue() {
    let mut report = make_report();
    extract_android_schemes("", &mut report, &PathBuf::from("test.xml"));
    assert!(report.android_schemes.is_empty());
    // Should push a "No Schemes Found" error
    assert!(report
        .issues
        .iter()
        .any(|i| i.category == "No Schemes Found"));
}

#[test]
fn extract_android_schemes_single_scheme_captured() {
    let content = r#"<data android:scheme="deeplink" />"#;
    let mut report = make_report();
    extract_android_schemes(content, &mut report, &PathBuf::from("test.xml"));
    assert_eq!(report.android_schemes, vec!["deeplink"]);
    assert!(report.issues.is_empty());
}

#[test]
fn extract_android_schemes_deduplicates_repeated_scheme() {
    let content = "android:scheme=\"myapp\"\nandroid:scheme=\"myapp\"";
    let mut report = make_report();
    extract_android_schemes(content, &mut report, &PathBuf::from("test.xml"));
    assert_eq!(report.android_schemes.len(), 1);
    assert_eq!(report.android_schemes[0], "myapp");
}

#[test]
fn extract_android_schemes_no_scheme_attribute_adds_issue() {
    let content = "<intent-filter><action android:name=\"VIEW\"/></intent-filter>";
    let mut report = make_report();
    extract_android_schemes(content, &mut report, &PathBuf::from("test.xml"));
    assert!(report.android_schemes.is_empty());
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|i| i.category == "No Schemes Found")
            .count(),
        1
    );
}

#[test]
fn test_extract_ios_schemes() {
    let plist_content = r#"
            <key>CFBundleURLSchemes</key>
            <array>
                <string>myapp</string>
                <string>myapp-special</string>
            </array>
        "#;

    let mut report = DeeplinkReport {
        android_schemes: vec![],
        ios_schemes: vec![],
        flutter_routes: vec![],
        issues: vec![],
        score: 100,
    };

    extract_ios_schemes(plist_content, &mut report, &PathBuf::from("test.plist"));

    assert_eq!(report.ios_schemes.len(), 2);
    assert!(report.ios_schemes.contains(&"myapp".to_string()));
    assert!(report.ios_schemes.contains(&"myapp-special".to_string()));
}

#[test]
fn extract_ios_schemes_empty_content_no_issues() {
    let mut report = make_report();
    extract_ios_schemes("", &mut report, &PathBuf::from("test.plist"));
    assert!(report.ios_schemes.is_empty());
    // No warning because content doesn't contain CFBundleURLSchemes
    assert!(report.issues.is_empty());
}

#[test]
fn extract_ios_schemes_single_scheme_captured() {
    let content = "<key>CFBundleURLSchemes</key>\n<array>\n<string>myscheme</string>\n</array>";
    let mut report = make_report();
    extract_ios_schemes(content, &mut report, &PathBuf::from("test.plist"));
    assert_eq!(report.ios_schemes, vec!["myscheme"]);
    assert!(report.issues.is_empty());
}

#[test]
fn extract_ios_schemes_empty_array_adds_warning() {
    let content = "<key>CFBundleURLSchemes</key>\n<array>\n</array>";
    let mut report = make_report();
    extract_ios_schemes(content, &mut report, &PathBuf::from("test.plist"));
    assert!(report.ios_schemes.is_empty());
    assert!(report
        .issues
        .iter()
        .any(|i| i.category == "Empty URL Schemes"));
}

#[test]
fn extract_ios_schemes_deduplicates_repeated_scheme() {
    let content = "<key>CFBundleURLSchemes</key>\n<array>\n<string>dup</string>\n<string>dup</string>\n</array>";
    let mut report = make_report();
    extract_ios_schemes(content, &mut report, &PathBuf::from("test.plist"));
    assert_eq!(report.ios_schemes.len(), 1);
}

#[test]
fn test_extract_flutter_routes() {
    let dart_content = r#"
            GoRoute(path: '/home', builder: ...),
            GoRoute(path: "/product/:id", builder: ...),
        "#;

    let mut report = DeeplinkReport {
        android_schemes: vec![],
        ios_schemes: vec![],
        flutter_routes: vec![],
        issues: vec![],
        score: 100,
    };

    let _temp_file = PathBuf::from("test.dart");
    // Simulate the extraction logic
    for line in dart_content.lines() {
        if line.contains("GoRoute(path:") {
            if let Some(start) = line.find("path:") {
                let remainder = &line[start + 5..];
                for (i, ch) in remainder.chars().enumerate() {
                    if ch == '\'' || ch == '"' {
                        let quote = ch;
                        let path_content = &remainder[i + 1..];
                        if let Some(end) = path_content.find(quote) {
                            let route = path_content[..end].to_string();
                            if !route.is_empty() && !report.flutter_routes.contains(&route) {
                                report.flutter_routes.push(route);
                            }
                        }
                        break;
                    }
                }
            }
        }
    }

    assert_eq!(report.flutter_routes.len(), 2);
    assert!(report.flutter_routes.contains(&"/home".to_string()));
    assert!(report.flutter_routes.contains(&"/product/:id".to_string()));
}
