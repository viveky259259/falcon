//! Localization Coverage Module — Analyzes Flutter project localization files
//! (ARB, plus slang and easy_localization JSON).
//!
//! This module provides comprehensive localization (l10n) auditing for Flutter projects,
//! detecting and reporting on:
//! - **Missing translations** — Keys present in the template ARB but missing in other locale ARBs
//! - **Extra/orphaned keys** — Keys in locale ARBs that don't exist in the template
//! - **Unused l10n keys** — Keys defined in ARB files but never referenced in Dart code
//! - **Placeholder mismatches** — Template has `{name}` placeholder but translation is missing it
//! - **Empty translations** — Keys with empty string values
//! - **Locale coverage score** — Per-locale and overall coverage percentages
//!
//! # Example
//!
//! ```ignore
//! let report = analyze_l10n_coverage(Path::new("."))?;
//! print_l10n_report(&report);
//! write_l10n_html_report(&report, Path::new("l10n_coverage.html"))?;
//! ```

use anyhow::Result;
use colored::Colorize;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

mod json_formats;

/// Severity level for localization issues
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum L10nSeverity {
    Info,
    Warning,
    Error,
}

impl L10nSeverity {
    fn score_deduction(&self) -> u32 {
        match self {
            L10nSeverity::Info => 2,
            L10nSeverity::Warning => 5,
            L10nSeverity::Error => 10,
        }
    }

    fn symbol(&self) -> &'static str {
        match self {
            L10nSeverity::Info => "ℹ",
            L10nSeverity::Warning => "⚠",
            L10nSeverity::Error => "✕",
        }
    }

    fn color_name(&self) -> &'static str {
        match self {
            L10nSeverity::Info => "cyan",
            L10nSeverity::Warning => "yellow",
            L10nSeverity::Error => "red",
        }
    }
}

/// Detailed issue with localization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct L10nIssue {
    pub severity: L10nSeverity,
    pub category: String, // "Missing", "Extra", "Unused", "Placeholder", "Empty"
    pub locale: String,
    pub key: String,
    pub detail: String,
    pub suggestion: String,
}

/// Per-locale localization report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocaleReport {
    pub locale: String,
    pub file: PathBuf,
    pub total_keys: usize,
    pub missing_keys: Vec<String>,
    pub extra_keys: Vec<String>,
    pub empty_values: Vec<String>,
    pub placeholder_mismatches: Vec<String>,
    pub coverage_pct: f64,
}

/// Complete localization coverage report
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct L10nCoverageReport {
    pub template_locale: String,
    pub template_key_count: usize,
    pub locales: Vec<LocaleReport>,
    pub unused_keys: Vec<String>,
    pub overall_coverage_pct: f64,
    pub score: u32, // 0-100
    pub issues: Vec<L10nIssue>,
}

/// Represents a parsed ARB file
#[derive(Debug, Clone)]
struct ArbFile {
    locale: String,
    path: PathBuf,
    keys: HashMap<String, ArbValue>,
}

/// Represents a value in an ARB file
#[derive(Debug, Clone)]
struct ArbValue {
    text: String,
    placeholders: Vec<String>,
}

/// Find all ARB files in a Flutter project
fn find_arb_files(path: &Path) -> Result<Vec<PathBuf>> {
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
fn parse_arb_file(path: &Path) -> Result<ArbFile> {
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
fn locale_from_filename(stem: &str) -> String {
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
fn extract_placeholders(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut placeholders = Vec::new();
    collect_placeholders(&chars, &mut placeholders);
    placeholders.sort();
    placeholders.dedup();
    placeholders
}

/// Index just past the `}` that closes the `{` at `open`, if any.
fn matching_brace(chars: &[char], open: usize) -> Option<usize> {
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

fn collect_placeholders(chars: &[char], out: &mut Vec<String>) {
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
fn find_dart_files(path: &Path) -> Result<Vec<PathBuf>> {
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
fn find_used_keys(dart_files: &[PathBuf]) -> Result<HashSet<String>> {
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
fn find_keys_in_content(content: &str, used_keys: &mut HashSet<String>) {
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
fn configured_template_file(project: &Path) -> Option<String> {
    let config = fs::read_to_string(project.join("l10n.yaml")).ok()?;
    config.lines().find_map(|line| {
        let value = line.trim().strip_prefix("template-arb-file:")?;
        let value = value.split('#').next()?.trim().trim_matches(['"', '\'']);
        (!value.is_empty()).then(|| value.to_string())
    })
}

/// Determine the template (base) ARB file
fn identify_template_file(arb_files: &[ArbFile]) -> Option<&ArbFile> {
    // Look for app_en.arb or similar patterns
    for arb in arb_files {
        if arb.locale == "en" || arb.locale == "base" {
            return Some(arb);
        }
    }

    // Fallback to first file
    arb_files.first()
}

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
fn analyze_arb_files(path: &Path, arb_paths: Vec<PathBuf>) -> Result<L10nCoverageReport> {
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
fn build_report(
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

/// Print a beautiful localization coverage report to stdout
pub fn print_l10n_report(report: &L10nCoverageReport) {
    println!();
    println!("{}", "📋 LOCALIZATION COVERAGE REPORT".bright_cyan().bold());
    println!("{}", "=".repeat(60).cyan());

    // Header information
    println!(
        "Template Locale: {} | Keys: {}",
        report.template_locale.cyan(),
        report.template_key_count.to_string().yellow()
    );
    println!(
        "{}",
        format!(
            "Overall Coverage: {:.1}% | Score: {}/100",
            report.overall_coverage_pct, report.score
        )
        .bright_white()
    );
    println!();

    // Locale coverage matrix
    println!("{}", "LOCALE COVERAGE MATRIX".bright_cyan().bold());
    println!("{}", "-".repeat(60).cyan());

    // Header row
    print!("{:<12}", "Locale");
    print!("{:>10}", "Keys");
    print!("{:>10}", "Missing");
    print!("{:>10}", "Extra");
    print!("{:>10}", "Coverage");
    println!();
    println!("{}", "-".repeat(60).cyan());

    for locale in &report.locales {
        let coverage_str = format!("{:.1}%", locale.coverage_pct);
        let coverage_color = if locale.coverage_pct >= 95.0 {
            coverage_str.bright_green()
        } else if locale.coverage_pct >= 80.0 {
            coverage_str.bright_yellow()
        } else {
            coverage_str.bright_red()
        };

        print!("{:<12}", locale.locale.cyan());
        print!("{:>10}", locale.total_keys.to_string().white());
        print!("{:>10}", locale.missing_keys.len().to_string().bright_red());
        print!(
            "{:>10}",
            locale.extra_keys.len().to_string().bright_yellow()
        );
        print!("{:>10}", coverage_color);
        println!();
    }

    println!();

    // Issues summary
    if !report.issues.is_empty() {
        println!("{}", "ISSUES SUMMARY".bright_cyan().bold());
        println!("{}", "-".repeat(60).cyan());

        let mut errors = 0;
        let mut warnings = 0;
        let mut infos = 0;

        for issue in &report.issues {
            match issue.severity {
                L10nSeverity::Error => errors += 1,
                L10nSeverity::Warning => warnings += 1,
                L10nSeverity::Info => infos += 1,
            }
        }

        if errors > 0 {
            println!(
                "  {} {}",
                L10nSeverity::Error.symbol().bright_red(),
                format!("{} errors", errors).bright_red()
            );
        }
        if warnings > 0 {
            println!(
                "  {} {}",
                L10nSeverity::Warning.symbol().bright_yellow(),
                format!("{} warnings", warnings).bright_yellow()
            );
        }
        if infos > 0 {
            println!(
                "  {} {}",
                L10nSeverity::Info.symbol().bright_cyan(),
                format!("{} info", infos).bright_cyan()
            );
        }
        println!();
    }

    // Top issues
    if !report.issues.is_empty() {
        println!("{}", "TOP ISSUES".bright_cyan().bold());
        println!("{}", "-".repeat(60).cyan());

        // Group by category
        let mut by_category: std::collections::BTreeMap<&str, Vec<_>> =
            std::collections::BTreeMap::new();
        for issue in &report.issues {
            by_category
                .entry(issue.category.as_str())
                .or_insert_with(Vec::new)
                .push(issue);
        }

        for (category, issues) in by_category {
            let count = issues.len();
            println!(
                "{} ({} {})",
                category.bright_magenta(),
                count,
                if count == 1 { "issue" } else { "issues" }
            );

            for issue in issues.iter().take(3) {
                println!(
                    "  {} [{}] {}: {}",
                    issue.severity.symbol(),
                    issue.locale,
                    issue.key.yellow(),
                    issue.detail
                );
                println!("    {} {}", "→".cyan(), issue.suggestion);
            }

            if count > 3 {
                println!("  {} ... and {} more", "...".dimmed(), count - 3);
            }
            println!();
        }
    }

    // Unused keys
    if !report.unused_keys.is_empty() {
        println!("{}", "UNUSED KEYS".bright_cyan().bold());
        println!("{}", "-".repeat(60).cyan());
        for key in report.unused_keys.iter().take(5) {
            println!("  {} {}", "◦".cyan(), key.yellow());
        }
        if report.unused_keys.len() > 5 {
            println!(
                "  {} ... and {} more",
                "...".dimmed(),
                report.unused_keys.len() - 5
            );
        }
        println!();
    }

    println!("{}", "=".repeat(60).cyan());
}

/// Write an HTML report for localization coverage
pub fn write_l10n_html_report(report: &L10nCoverageReport, path: &Path) -> Result<()> {
    let html_content = generate_html_report(report);
    fs::write(path, html_content)?;
    Ok(())
}

/// Generate HTML content for localization report
fn generate_html_report(report: &L10nCoverageReport) -> String {
    let mut html = String::from(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Localization Coverage Report</title>
    <style>
        * { margin: 0; padding: 0; box-sizing: border-box; }
        body {
            font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Oxygen, Ubuntu, Cantarell, sans-serif;
            background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
            min-height: 100vh;
            padding: 40px 20px;
        }
        .container {
            max-width: 1200px;
            margin: 0 auto;
            background: white;
            border-radius: 12px;
            box-shadow: 0 20px 60px rgba(0,0,0,0.3);
            overflow: hidden;
        }
        .header {
            background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
            color: white;
            padding: 40px;
        }
        .header h1 {
            font-size: 32px;
            margin-bottom: 10px;
        }
        .header p {
            opacity: 0.9;
            font-size: 14px;
        }
        .stats {
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
            gap: 20px;
            padding: 40px;
            background: #f8f9fa;
            border-bottom: 1px solid #e9ecef;
        }
        .stat {
            text-align: center;
        }
        .stat-value {
            font-size: 32px;
            font-weight: bold;
            color: #667eea;
            margin-bottom: 5px;
        }
        .stat-label {
            font-size: 14px;
            color: #6c757d;
            text-transform: uppercase;
            letter-spacing: 0.5px;
        }
        .content {
            padding: 40px;
        }
        .section {
            margin-bottom: 40px;
        }
        .section h2 {
            font-size: 20px;
            color: #333;
            margin-bottom: 20px;
            padding-bottom: 10px;
            border-bottom: 2px solid #667eea;
        }
        table {
            width: 100%;
            border-collapse: collapse;
            margin-bottom: 20px;
        }
        thead {
            background: #f8f9fa;
            font-weight: 600;
            color: #333;
        }
        th {
            padding: 12px;
            text-align: left;
            font-size: 13px;
            text-transform: uppercase;
            letter-spacing: 0.5px;
            color: #6c757d;
        }
        td {
            padding: 12px;
            border-bottom: 1px solid #e9ecef;
        }
        tr:hover {
            background: #f8f9fa;
        }
        .coverage-bar {
            width: 100%;
            height: 20px;
            background: #e9ecef;
            border-radius: 10px;
            overflow: hidden;
            margin: 5px 0;
        }
        .coverage-fill {
            height: 100%;
            background: linear-gradient(90deg, #28a745 0%, #ffc107 50%, #dc3545 100%);
            transition: width 0.3s ease;
        }
        .badge {
            display: inline-block;
            padding: 4px 8px;
            border-radius: 4px;
            font-size: 12px;
            font-weight: 600;
            text-transform: uppercase;
        }
        .badge-error { background: #f8d7da; color: #721c24; }
        .badge-warning { background: #fff3cd; color: #856404; }
        .badge-info { background: #d1ecf1; color: #0c5460; }
        .issue-list {
            background: #f8f9fa;
            border-radius: 8px;
            padding: 20px;
            margin-bottom: 20px;
        }
        .issue-item {
            padding: 12px;
            border-left: 4px solid #667eea;
            margin-bottom: 12px;
            background: white;
            border-radius: 4px;
        }
        .issue-item:last-child {
            margin-bottom: 0;
        }
        .issue-key {
            font-weight: 600;
            color: #333;
            margin-bottom: 5px;
        }
        .issue-detail {
            font-size: 13px;
            color: #6c757d;
            margin-bottom: 5px;
        }
        .issue-suggestion {
            font-size: 13px;
            color: #667eea;
            font-style: italic;
        }
        .footer {
            background: #f8f9fa;
            padding: 20px 40px;
            text-align: center;
            color: #6c757d;
            font-size: 12px;
        }
        .progress-excellent { color: #28a745; }
        .progress-good { color: #ffc107; }
        .progress-poor { color: #dc3545; }
    </style>
</head>
<body>
    <div class="container">
"#,
    );

    // Header
    html.push_str(
        r#"        <div class="header">
            <h1>📋 Localization Coverage Report</h1>
            <p>Flutter/Dart Project Localization Analysis</p>
        </div>
"#,
    );

    // Stats
    html.push_str(&format!(
        r#"        <div class="stats">
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Template Keys</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}</div>
                <div class="stat-label">Locales</div>
            </div>
            <div class="stat">
                <div class="stat-value" class="progress-{}">{:.1}%</div>
                <div class="stat-label">Overall Coverage</div>
            </div>
            <div class="stat">
                <div class="stat-value">{}/100</div>
                <div class="stat-label">Quality Score</div>
            </div>
        </div>
"#,
        report.template_key_count,
        report.locales.len(),
        if report.overall_coverage_pct >= 95.0 {
            "excellent"
        } else if report.overall_coverage_pct >= 80.0 {
            "good"
        } else {
            "poor"
        },
        report.overall_coverage_pct,
        report.score
    ));

    // Content
    html.push_str(
        r#"        <div class="content">
"#,
    );

    // Locale Coverage Table
    html.push_str(
        r#"            <div class="section">
                <h2>Locale Coverage Matrix</h2>
                <table>
                    <thead>
                        <tr>
                            <th>Locale</th>
                            <th>Keys</th>
                            <th>Missing</th>
                            <th>Extra</th>
                            <th>Empty</th>
                            <th>Coverage</th>
                        </tr>
                    </thead>
                    <tbody>
"#,
    );

    for locale in &report.locales {
        let coverage_class = if locale.coverage_pct >= 95.0 {
            "progress-excellent"
        } else if locale.coverage_pct >= 80.0 {
            "progress-good"
        } else {
            "progress-poor"
        };

        html.push_str(&format!(
            r#"                        <tr>
                            <td><strong>{}</strong><br><small>{}</small></td>
                            <td>{}</td>
                            <td><span class="badge badge-error">{}</span></td>
                            <td><span class="badge badge-warning">{}</span></td>
                            <td><span class="badge badge-warning">{}</span></td>
                            <td>
                                <div class="coverage-bar">
                                    <div class="coverage-fill" style="width: {:.1}%"></div>
                                </div>
                                <span class="{}">{:.1}%</span>
                            </td>
                        </tr>
"#,
            locale.locale,
            locale.file.display(),
            locale.total_keys,
            locale.missing_keys.len(),
            locale.extra_keys.len(),
            locale.empty_values.len(),
            locale.coverage_pct,
            coverage_class,
            locale.coverage_pct
        ));
    }

    html.push_str(
        r#"                    </tbody>
                </table>
            </div>
"#,
    );

    // Issues
    if !report.issues.is_empty() {
        html.push_str(
            r#"            <div class="section">
                <h2>Issues</h2>
"#,
        );

        let mut by_category: std::collections::BTreeMap<&str, Vec<_>> =
            std::collections::BTreeMap::new();
        for issue in &report.issues {
            by_category
                .entry(issue.category.as_str())
                .or_insert_with(Vec::new)
                .push(issue);
        }

        for (category, issues) in by_category {
            let badge_class = if category == "Missing" || category == "Placeholder" {
                "badge-error"
            } else if category == "Extra" || category == "Empty" {
                "badge-warning"
            } else {
                "badge-info"
            };

            html.push_str(&format!(
                r#"                <div style="margin-bottom: 30px;">
                    <h3>{} <span class="badge {}">{} {}</span></h3>
                    <div class="issue-list">
"#,
                category,
                badge_class,
                issues.len(),
                if issues.len() == 1 { "issue" } else { "issues" }
            ));

            for issue in issues.iter().take(10) {
                html.push_str(&format!(
                    r#"                        <div class="issue-item">
                            <div class="issue-key">{} [{}]</div>
                            <div class="issue-detail">{}</div>
                            <div class="issue-suggestion">💡 {}</div>
                        </div>
"#,
                    issue.key, issue.locale, issue.detail, issue.suggestion
                ));
            }

            if issues.len() > 10 {
                html.push_str(&format!(
                    r#"                        <div style="text-align: center; padding: 10px; color: #999;">
                            ... and {} more issues
                        </div>
"#,
                    issues.len() - 10
                ));
            }

            html.push_str(
                r#"                    </div>
                </div>
"#,
            );
        }

        html.push_str(
            r#"            </div>
"#,
        );
    }

    // Unused keys
    if !report.unused_keys.is_empty() {
        html.push_str(&format!(
            r#"            <div class="section">
                <h2>Unused Keys ({} total)</h2>
                <div class="issue-list">
"#,
            report.unused_keys.len()
        ));

        for key in report.unused_keys.iter().take(20) {
            html.push_str(&format!(
                r#"                    <div class="issue-item" style="border-left-color: #999;">
                        <div class="issue-key">{}</div>
                        <div class="issue-detail">Defined but never referenced in code</div>
                    </div>
"#,
                key
            ));
        }

        if report.unused_keys.len() > 20 {
            html.push_str(&format!(
                r#"                    <div style="text-align: center; padding: 10px; color: #999;">
                        ... and {} more unused keys
                    </div>
"#,
                report.unused_keys.len() - 20
            ));
        }

        html.push_str(
            r#"                </div>
            </div>
"#,
        );
    }

    html.push_str(
        r#"        </div>
        <div class="footer">
            <p>Generated by Falcon - Flutter/Dart Static Analysis CLI</p>
        </div>
    </div>
</body>
</html>
"#,
    );

    html
}

#[cfg(test)]
mod tests;
