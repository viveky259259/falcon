use super::*;

/// Outcome of a localization audit.
#[derive(Debug, Clone)]
pub enum L10nAudit {
    /// Translation files were found and compared against the base locale.
    Report {
        report: L10nCoverageReport,
        /// Human-readable format name, e.g. "ARB" or "slang JSON".
        format: String,
        /// Caveats about what this run could and couldn't check.
        notes: Vec<String>,
    },
    /// The project has no localization files, so there is nothing to check.
    NothingToCheck,
    /// A localization setup was found in a form this audit can't read yet.
    Unsupported { format: String, detail: String },
}

/// Audit localization coverage, telling "no localization" and "unsupported
/// format" apart from real failures (unreadable or invalid files).
///
/// ARB files take precedence; otherwise slang and easy_localization JSON
/// translations are detected and compared key by key with the base locale.
pub fn audit_l10n(path: &Path) -> Result<L10nAudit> {
    crate::paths::require_dir(path)?;
    let mut arb_paths = find_arb_files(path)?;
    arb_paths.sort();
    if !arb_paths.is_empty() {
        let report = analyze_arb_files(path, arb_paths)?;
        return Ok(L10nAudit::Report {
            report,
            format: "ARB".to_string(),
            notes: Vec::new(),
        });
    }

    let setup = match json_formats::detect(path) {
        json_formats::Detection::None => return Ok(L10nAudit::NothingToCheck),
        json_formats::Detection::Unsupported { format, detail } => {
            return Ok(L10nAudit::Unsupported { format, detail })
        }
        json_formats::Detection::Json(setup) => setup,
    };

    let files = json_formats::load(&setup);
    if files.is_empty() {
        anyhow::bail!("Failed to parse any {} translation files", setup.format);
    }
    let template_idx = json_formats::template_index(&files, &setup.base_locale)
        .ok_or_else(|| anyhow::anyhow!("Could not identify the base locale file"))?;
    let template = &files[template_idx];

    let mut notes =
        vec!["Unused-key detection is only available for ARB projects; skipped.".to_string()];
    let regional_base = format!("{}-", setup.base_locale);
    if template.locale != setup.base_locale && !template.locale.starts_with(&regional_base) {
        notes.push(format!(
            "No '{}' base locale file found; using '{}' as the template.",
            setup.base_locale, template.locale
        ));
    }

    Ok(L10nAudit::Report {
        report: build_report(template, &files, None),
        format: setup.format.to_string(),
        notes,
    })
}

/// Analyze localization coverage for a Flutter project.
///
/// Returns an error when the project has no supported localization files;
/// use [`audit_l10n`] to tell that apart from real failures.
pub fn analyze_l10n_coverage(path: &Path) -> Result<L10nCoverageReport> {
    match audit_l10n(path)? {
        L10nAudit::Report { report, .. } => Ok(report),
        L10nAudit::NothingToCheck => anyhow::bail!(
            "No ARB files found in the project (and no slang or easy_localization JSON translations)"
        ),
        L10nAudit::Unsupported { format, detail } => {
            anyhow::bail!("Unsupported localization format ({}): {}", format, detail)
        }
    }
}

/// Parse ARB files and compare every locale with the template ARB.
pub(super) fn analyze_arb_files(
    path: &Path,
    arb_paths: Vec<PathBuf>,
) -> Result<L10nCoverageReport> {
    // Parse all ARB files
    let mut arb_files = Vec::new();
    for arb_path in arb_paths {
        match parse_arb_file(&arb_path) {
            Ok(arb) => arb_files.push(arb),
            Err(e) => {
                log::warn!("Failed to parse {}: {}", arb_path.display(), e);
            }
        }
    }

    if arb_files.is_empty() {
        anyhow::bail!("Failed to parse any ARB files");
    }

    // Identify template file
    let configured = configured_template_file(path);
    let template = configured
        .as_deref()
        .and_then(|name| {
            arb_files
                .iter()
                .find(|a| a.path.file_name().is_some_and(|f| f == name))
        })
        .or_else(|| identify_template_file(&arb_files))
        .ok_or_else(|| anyhow::anyhow!("Could not identify template ARB file"))?;

    // Find used keys
    let dart_files = find_dart_files(path).unwrap_or_default();
    let used_keys = find_used_keys(&dart_files).unwrap_or_default();

    Ok(build_report(template, &arb_files, Some(&used_keys)))
}

/// Compare each locale with the template. `used_keys` is `None` when key
/// usage in Dart code can't be determined, which skips the unused-key check.
pub(super) fn build_report(
    template: &ArbFile,
    arb_files: &[ArbFile],
    used_keys: Option<&HashSet<String>>,
) -> L10nCoverageReport {
    let template_locale = template.locale.clone();
    let template_key_count = template.keys.len();

    // Identify unused keys
    let mut unused_keys: Vec<String> = match used_keys {
        Some(used) => template
            .keys
            .keys()
            .filter(|k| !used.contains(*k))
            .cloned()
            .collect(),
        None => Vec::new(),
    };
    unused_keys.sort();

    // Generate per-locale reports
    let mut locale_reports = Vec::new();
    let mut all_issues = Vec::new();

    for arb in arb_files {
        if arb.path == template.path {
            continue; // Skip template itself
        }

        let mut missing_keys: Vec<String> = template
            .keys
            .keys()
            .filter(|k| !arb.keys.contains_key(*k))
            .cloned()
            .collect();

        let mut extra_keys: Vec<String> = arb
            .keys
            .keys()
            .filter(|k| !template.keys.contains_key(*k))
            .cloned()
            .collect();

        let mut empty_values: Vec<String> = arb
            .keys
            .iter()
            .filter(|(_, v)| v.text.trim().is_empty())
            .map(|(k, _)| k.clone())
            .collect();

        let mut placeholder_mismatches = Vec::new();
        for (key, template_value) in &template.keys {
            if let Some(locale_value) = arb.keys.get(key) {
                let template_placeholders = &template_value.placeholders;
                let locale_placeholders = &locale_value.placeholders;

                // Check if placeholders don't match
                if template_placeholders.len() != locale_placeholders.len()
                    || !template_placeholders
                        .iter()
                        .all(|p| locale_placeholders.contains(p))
                {
                    placeholder_mismatches.push(key.clone());
                }
            }
        }

        missing_keys.sort();
        extra_keys.sort();
        empty_values.sort();
        placeholder_mismatches.sort();

        // Calculate coverage
        let translated_keys = arb.keys.len() - extra_keys.len();
        let coverage_pct = if template_key_count > 0 {
            (translated_keys as f64 / template_key_count as f64) * 100.0
        } else {
            0.0
        };

        // Generate issues for this locale
        for key in &missing_keys {
            all_issues.push(L10nIssue {
                severity: L10nSeverity::Error,
                category: "Missing".to_string(),
                locale: arb.locale.clone(),
                key: key.clone(),
                detail: format!(
                    "Key '{}' is defined in template but missing in {}",
                    key, arb.locale
                ),
                suggestion: format!("Add translation for '{}' in {}", key, arb.locale),
            });
        }

        for key in &extra_keys {
            all_issues.push(L10nIssue {
                severity: L10nSeverity::Warning,
                category: "Extra".to_string(),
                locale: arb.locale.clone(),
                key: key.clone(),
                detail: format!("Key '{}' exists in {} but not in template", key, arb.locale),
                suggestion: format!("Remove '{}' from {} or add to template", key, arb.locale),
            });
        }

        for key in &empty_values {
            all_issues.push(L10nIssue {
                severity: L10nSeverity::Warning,
                category: "Empty".to_string(),
                locale: arb.locale.clone(),
                key: key.clone(),
                detail: format!("Key '{}' has an empty translation in {}", key, arb.locale),
                suggestion: format!("Provide a translation for '{}' in {}", key, arb.locale),
            });
        }

        for key in &placeholder_mismatches {
            all_issues.push(L10nIssue {
                severity: L10nSeverity::Error,
                category: "Placeholder".to_string(),
                locale: arb.locale.clone(),
                key: key.clone(),
                detail: format!(
                    "Placeholders mismatch for '{}' between template and {}",
                    key, arb.locale
                ),
                suggestion: format!(
                    "Ensure placeholders in '{}' match the template version",
                    key
                ),
            });
        }

        locale_reports.push(LocaleReport {
            locale: arb.locale.clone(),
            file: arb.path.clone(),
            total_keys: arb.keys.len(),
            missing_keys,
            extra_keys,
            empty_values,
            placeholder_mismatches,
            coverage_pct,
        });
    }

    // Add unused keys issues
    for key in &unused_keys {
        all_issues.push(L10nIssue {
            severity: L10nSeverity::Info,
            category: "Unused".to_string(),
            locale: template_locale.clone(),
            key: key.clone(),
            detail: format!("Key '{}' is defined but never used in code", key),
            suggestion: format!(
                "Consider removing unused key '{}' from localization files",
                key
            ),
        });
    }

    // Calculate overall coverage
    // Keys a locale has beyond the template are not coverage.
    let total_translated = locale_reports
        .iter()
        .map(|l| l.total_keys - l.extra_keys.len())
        .sum::<usize>();
    let total_expected = locale_reports.len() * template_key_count;
    let overall_coverage_pct = if total_expected > 0 {
        (total_translated as f64 / total_expected as f64) * 100.0
    } else {
        0.0
    };

    // Calculate score (0-100)
    let mut score = 100u32;
    for issue in &all_issues {
        score = score.saturating_sub(issue.severity.score_deduction());
    }

    L10nCoverageReport {
        template_locale,
        template_key_count,
        locales: locale_reports,
        unused_keys,
        overall_coverage_pct,
        score,
        issues: all_issues,
    }
}
