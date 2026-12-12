use super::*;

pub(super) fn validate_android_manifest(path: &Path, report: &mut DeeplinkReport) {
    let manifest_path = path.join("android/app/src/main/AndroidManifest.xml");

    if !manifest_path.exists() {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "Android",
            category: "Missing File",
            file: manifest_path.clone(),
            detail: "AndroidManifest.xml not found".to_string(),
            suggestion: "Ensure your Flutter app has an Android module with AndroidManifest.xml"
                .to_string(),
        });
        return;
    }

    let content = match std::fs::read_to_string(&manifest_path) {
        Ok(c) => c,
        Err(e) => {
            report.issues.push(DeeplinkIssue {
                severity: DeeplinkSeverity::Warning,
                platform: "Android",
                category: "File Read Error",
                file: manifest_path,
                detail: format!("Failed to read AndroidManifest.xml: {}", e),
                suggestion: "Check file permissions and ensure the file is valid XML".to_string(),
            });
            return;
        }
    };

    // Check for intent-filter and deep link configuration
    let has_intent_filter = content.contains("intent-filter");
    let has_browsable = content.contains("android.intent.category.BROWSABLE");

    if !has_intent_filter {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Error,
            platform: "Android",
            category: "Missing Intent Filter",
            file: manifest_path.clone(),
            detail: "No intent-filter found for deep links".to_string(),
            suggestion:
                "Add an intent-filter with action VIEW and category BROWSABLE to your activity"
                    .to_string(),
        });
    }

    if !has_browsable {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Error,
            platform: "Android",
            category: "Missing BROWSABLE Category",
            file: manifest_path.clone(),
            detail: "BROWSABLE category not found in intent-filter".to_string(),
            suggestion: "Add android.intent.category.BROWSABLE to allow browser to open your app"
                .to_string(),
        });
    }

    // Extract schemes
    extract_android_schemes(&content, report, &manifest_path);

    // Check for App Links configuration (autoVerify)
    let has_app_links_intent_filter = content.contains("intent-filter");
    let has_auto_verify = content.contains("autoVerify");

    if has_app_links_intent_filter && !has_auto_verify {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "Android",
            category: "App Links Not Verified",
            file: manifest_path.clone(),
            detail: "autoVerify=\"true\" not found for App Links".to_string(),
            suggestion:
                "Add autoVerify=\"true\" to your intent-filter for automatic domain verification"
                    .to_string(),
        });
    }

    // Check for HTTPS enforcement
    if content.contains("android:scheme=\"http\"") {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "Android",
            category: "Insecure Scheme",
            file: manifest_path,
            detail: "HTTP scheme found instead of HTTPS".to_string(),
            suggestion: "Use https:// scheme for App Links to improve security and app trust"
                .to_string(),
        });
    }
}

pub(super) fn extract_android_schemes(
    content: &str,
    report: &mut DeeplinkReport,
    manifest_path: &Path,
) {
    for line in content.lines() {
        if line.contains("android:scheme") {
            // Extract scheme value from android:scheme="value"
            if let Some(start) = line.find("android:scheme=\"") {
                let start = start + "android:scheme=\"".len();
                if let Some(end) = line[start..].find('"') {
                    let scheme = line[start..start + end].to_string();
                    if !scheme.is_empty() && !report.android_schemes.contains(&scheme) {
                        report.android_schemes.push(scheme);
                    }
                }
            }
        }
    }

    if report.android_schemes.is_empty() {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Error,
            platform: "Android",
            category: "No Schemes Found",
            file: manifest_path.to_path_buf(),
            detail: "No URL schemes defined in AndroidManifest.xml".to_string(),
            suggestion: "Define at least one URL scheme using android:scheme attribute".to_string(),
        });
    }
}

pub(super) fn validate_ios_info_plist(path: &Path, report: &mut DeeplinkReport) {
    let plist_path = path.join("ios/Runner/Info.plist");

    if !plist_path.exists() {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "iOS",
            category: "Missing File",
            file: plist_path,
            detail: "Info.plist not found".to_string(),
            suggestion: "Ensure your Flutter app has an iOS module with Info.plist".to_string(),
        });
        return;
    }

    let content = match std::fs::read_to_string(&plist_path) {
        Ok(c) => c,
        Err(e) => {
            report.issues.push(DeeplinkIssue {
                severity: DeeplinkSeverity::Warning,
                platform: "iOS",
                category: "File Read Error",
                file: plist_path,
                detail: format!("Failed to read Info.plist: {}", e),
                suggestion: "Check file permissions and ensure the plist is valid".to_string(),
            });
            return;
        }
    };

    // Check for CFBundleURLTypes
    if !content.contains("CFBundleURLTypes") {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Error,
            platform: "iOS",
            category: "Missing URL Types",
            file: plist_path.clone(),
            detail: "CFBundleURLTypes not found in Info.plist".to_string(),
            suggestion: "Add CFBundleURLTypes array to define custom URL schemes for deep links"
                .to_string(),
        });
    }

    // Check for CFBundleURLSchemes
    if !content.contains("CFBundleURLSchemes") {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Error,
            platform: "iOS",
            category: "Missing URL Schemes",
            file: plist_path.clone(),
            detail: "CFBundleURLSchemes not found in Info.plist".to_string(),
            suggestion: "Define URL schemes within CFBundleURLTypes".to_string(),
        });
    }

    // Extract schemes
    extract_ios_schemes(&content, report, &plist_path);

    // Check for Associated Domains. The entitlement lives in the Runner's
    // .entitlements files, not in Info.plist.
    if !content.contains("NSAppTransportSecurity")
        && !content.contains("com.apple.developer.associated-domains")
        && !has_associated_domains_entitlement(path)
    {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Info,
            platform: "iOS",
            category: "Missing Universal Links Config",
            file: plist_path,
            detail: "Associated Domains or ATS configuration not found".to_string(),
            suggestion:
                "Consider adding Associated Domains entitlement for Universal Links support"
                    .to_string(),
        });
    }
}

pub(super) fn extract_ios_schemes(content: &str, report: &mut DeeplinkReport, plist_path: &Path) {
    let mut in_url_schemes = false;

    for line in content.lines() {
        if line.contains("CFBundleURLSchemes") {
            in_url_schemes = true;
            continue;
        }

        if in_url_schemes {
            if line.contains("</array>") {
                // Each CFBundleURLTypes entry has its own schemes array.
                in_url_schemes = false;
                continue;
            }
            if line.contains("<string>") {
                if let Some(start) = line.find("<string>") {
                    let start = start + "<string>".len();
                    if let Some(end) = line[start..].find("</string>") {
                        let scheme = line[start..start + end].to_string();
                        if !scheme.is_empty() && !report.ios_schemes.contains(&scheme) {
                            report.ios_schemes.push(scheme);
                        }
                    }
                }
            }
        }
    }

    if report.ios_schemes.is_empty() && content.contains("CFBundleURLSchemes") {
        report.issues.push(DeeplinkIssue {
            severity: DeeplinkSeverity::Warning,
            platform: "iOS",
            category: "Empty URL Schemes",
            file: plist_path.to_path_buf(),
            detail: "CFBundleURLSchemes array is empty".to_string(),
            suggestion: "Add at least one URL scheme to CFBundleURLSchemes".to_string(),
        });
    }
}
