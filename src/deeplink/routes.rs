use super::*;

pub(super) fn validate_flutter_routes(path: &Path, report: &mut DeeplinkReport) {
    let lib_path = path.join("lib");

    if !lib_path.exists() {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "Flutter",
            category: "Missing Directory",
            file: lib_path,
            detail: "lib directory not found".to_string(),
            suggestion: "Ensure you have a Flutter lib directory".to_string(),
        });
        return;
    }

    let dart_files: Vec<PathBuf> = WalkDir::new(&lib_path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "dart"))
        .map(|e| e.path().to_path_buf())
        .collect();

    if dart_files.is_empty() {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Info,
            platform: "Flutter",
            category: "No Dart Files",
            file: lib_path,
            detail: "No Dart files found in lib directory".to_string(),
            suggestion: "Create Dart files with route definitions".to_string(),
        });
        return;
    }

    // Extract routes from Dart files
    for dart_file in dart_files {
        extract_flutter_routes(&dart_file, report);
    }

    if report.flutter_routes.is_empty() {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "Flutter",
            category: "No Routes Found",
            file: lib_path,
            detail: "No GoRouter or Navigator routes found in Dart files".to_string(),
            suggestion: "Define routes using GoRoute or Navigator pushNamed".to_string(),
        });
    }
}

pub(super) fn extract_flutter_routes(dart_file: &Path, report: &mut DeeplinkReport) {
    let content = match std::fs::read_to_string(dart_file) {
        Ok(c) => c,
        Err(_) => return,
    };

    // Look for GoRoute(path: patterns
    for line in content.lines() {
        if line.contains("GoRoute(path:") || line.contains("path:") {
            // Extract path value from path: 'value' or path: "value"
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

        // Navigator route tables: routes: { '/profile': (context) => ... }
        if let Some(route) = route_map_key(line) {
            if !report.flutter_routes.contains(&route) {
                report.flutter_routes.push(route);
            }
        }

        // Look for pushNamed patterns like pushNamed('/route')
        if line.contains("pushNamed(") {
            if let Some(start) = line.find("pushNamed(") {
                let remainder = &line[start + 10..];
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
}

/// The route in a `'/path': (context) => ...` entry of a `routes:` map.
pub(super) fn route_map_key(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let quote = trimmed.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let rest = &trimmed[1..];
    let end = rest.find(quote)?;
    let route = &rest[..end];
    let after = rest[end + 1..].trim_start();
    (route.starts_with('/') && after.starts_with(':')).then(|| route.to_string())
}

/// Whether any `ios/Runner/*.entitlements` file declares Associated Domains.
pub(super) fn has_associated_domains_entitlement(project: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(project.join("ios/Runner")) else {
        return false;
    };
    entries.filter_map(|e| e.ok()).any(|e| {
        e.path()
            .extension()
            .is_some_and(|ext| ext == "entitlements")
            && std::fs::read_to_string(e.path())
                .is_ok_and(|c| c.contains("com.apple.developer.associated-domains"))
    })
}

pub(super) fn validate_cross_platform_consistency(report: &mut DeeplinkReport) {
    // Check for scheme mismatches between iOS and Android
    // http/https on Android are App Links; iOS serves those as Universal Links
    // through Associated Domains, never as CFBundleURLSchemes, so only custom
    // schemes are compared.
    let custom = |s: &&String| !matches!(s.as_str(), "http" | "https");
    let android_set: HashSet<_> = report
        .android_schemes
        .iter()
        .filter(custom)
        .cloned()
        .collect();
    let ios_set: HashSet<_> = report.ios_schemes.iter().filter(custom).cloned().collect();

    if !android_set.is_empty() && !ios_set.is_empty() {
        let intersection = android_set.intersection(&ios_set).count();

        if intersection == 0 {
            report.issues.push(DeeplinkIssue {
                severity: DeeplinkSeverity::Error,
                platform: "Cross-Platform",
                category: "Scheme Mismatch",
                file: PathBuf::new(),
                detail: format!(
                    "No matching schemes between iOS ({:?}) and Android ({:?})",
                    ios_set, android_set
                ),
                suggestion: "Ensure iOS and Android use the same URL schemes for consistency"
                    .to_string(),
            });
        }

        let only_android: Vec<_> = android_set.difference(&ios_set).cloned().collect();
        let only_ios: Vec<_> = ios_set.difference(&android_set).cloned().collect();

        if !only_android.is_empty() {
            report.issues.push(DeeplinkIssue {
                severity: DeeplinkSeverity::Warning,
                platform: "Cross-Platform",
                category: "Platform-Specific Schemes",
                file: PathBuf::new(),
                detail: format!("Schemes only in Android: {:?}", only_android),
                suggestion: "Add these schemes to iOS or remove them from Android for consistency"
                    .to_string(),
            });
        }

        if !only_ios.is_empty() {
            report.issues.push(DeeplinkIssue {
                severity: DeeplinkSeverity::Warning,
                platform: "Cross-Platform",
                category: "Platform-Specific Schemes",
                file: PathBuf::new(),
                detail: format!("Schemes only in iOS: {:?}", only_ios),
                suggestion: "Add these schemes to Android or remove them from iOS for consistency"
                    .to_string(),
            });
        }
    }

    // Check for unhandled deep link paths
    validate_route_handlers(report);
}

pub(super) fn validate_route_handlers(report: &mut DeeplinkReport) {
    // This is a simplified check for unhandled paths
    // In real usage, you'd parse more deeply
    if !report.android_schemes.is_empty() && report.flutter_routes.is_empty() {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "Flutter",
            category: "Unhandled Deep Links",
            file: PathBuf::new(),
            detail: "Deep links are configured in native code but no Flutter routes found"
                .to_string(),
            suggestion: "Add route handlers in your Flutter GoRouter or Navigator configuration"
                .to_string(),
        });
    }
}

pub(super) fn calculate_score(report: &DeeplinkReport) -> u32 {
    let mut score = 100i32;

    for issue in &report.issues {
        match issue.severity {
            DeeplinkSeverity::Error => score -= 15,
            DeeplinkSeverity::Warning => score -= 8,
            DeeplinkSeverity::Info => score -= 2,
        }
    }

    std::cmp::max(0, score) as u32
}
