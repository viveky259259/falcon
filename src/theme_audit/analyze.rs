use super::*;

/// Patterns for detecting theme issues
pub(super) struct ThemePatterns {
    pub(super) hardcoded_color_hex: Regex,
    pub(super) hardcoded_color_colors: Regex,
    pub(super) hardcoded_font_size: Regex,
    pub(super) hardcoded_edge_insets: Regex,
    pub(super) theme_reference: Regex,
    pub(super) material_color_shade: Regex,
    pub(super) text_style_definition: Regex,
    pub(super) material_app_pattern: Regex,
}

impl ThemePatterns {
    pub(super) fn new() -> Result<Self> {
        Ok(Self {
            // Match Color(0xFF...) or Color(0xff...)
            hardcoded_color_hex: Regex::new(r"Color\s*\(\s*0x[0-9a-fA-F]{8}\s*\)")?,
            // Match Colors.red, Colors.blue, Colors.green, etc.
            hardcoded_color_colors: Regex::new(r"Colors\.\w+")?,
            // Match fontSize: 14, fontSize:14, fontSize : 14 (with or without space)
            hardcoded_font_size: Regex::new(r"fontSize\s*:\s*\d+(?:\.\d+)?")?,
            // Match EdgeInsets.all(8.0), EdgeInsets.symmetric(horizontal: 16.0), etc.
            hardcoded_edge_insets: Regex::new(
                r"EdgeInsets\.(all|symmetric|only|fromLTRB)\s*\([^)]*\d",
            )?,
            // Match Theme.of(context) or context.theme
            theme_reference: Regex::new(r"Theme\.of\s*\(\s*context\s*\)|context\.theme")?,
            // Match Colors.blue[700], Colors.red[500], etc.
            material_color_shade: Regex::new(r"Colors\.\w+\s*\[\s*\d+\s*\]")?,
            // Match inline TextStyle constructors.
            text_style_definition: Regex::new(r"\bTextStyle\s*\(")?,
            // Match MaterialApp constructors.
            material_app_pattern: Regex::new(r"\bMaterialApp\s*\(")?,
        })
    }
}

/// File analysis state
pub(super) struct FileAnalysis {
    pub(super) path: PathBuf,
    pub(super) issues: Vec<ThemeIssue>,
    pub(super) hardcoded_colors: usize,
    pub(super) hardcoded_fonts: usize,
    pub(super) hardcoded_padding: usize,
    pub(super) theme_refs: usize,
}

/// Parse file and detect theme issues
pub(super) fn analyze_file(
    path: &Path,
    content: &str,
    patterns: &ThemePatterns,
) -> Result<FileAnalysis> {
    let mut analysis = FileAnalysis {
        path: path.to_path_buf(),
        issues: Vec::new(),
        hardcoded_colors: 0,
        hardcoded_fonts: 0,
        hardcoded_padding: 0,
        theme_refs: 0,
    };

    // Count theme references
    analysis.theme_refs = patterns.theme_reference.find_iter(content).count();

    let lines: Vec<&str> = content.lines().collect();

    for (line_idx, line) in lines.iter().enumerate() {
        let line_number = line_idx + 1;

        // Skip comments
        let trimmed = line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") {
            continue;
        }

        // Detect hardcoded hex colors
        if patterns.hardcoded_color_hex.is_match(line) {
            analysis.hardcoded_colors += 1;
            let matches: Vec<_> = patterns.hardcoded_color_hex.find_iter(line).collect();
            for m in matches {
                analysis.issues.push(ThemeIssue {
                    severity: ThemeSeverity::Error,
                    category: "Hardcoded Color".to_string(),
                    file: path.to_path_buf(),
                    line: line_number,
                    code_snippet: line.to_string(),
                    detail: format!("Found hardcoded hex color: {}", m.as_str()),
                    suggestion: "Use Theme.of(context).colorScheme.* instead of hardcoded colors"
                        .to_string(),
                });
            }
        }

        // Detect Colors.* usage (Warning level - could be in test or acceptable contexts)
        if patterns.hardcoded_color_colors.is_match(line)
            && !line.contains("Theme.of")
            && !line.contains("context.theme")
            && !trimmed.starts_with("//")
        {
            // Be more selective - only flag if it looks like a color assignment
            if line.contains("color:") || line.contains("Colors.") {
                analysis.hardcoded_colors += 1;
                let matches: Vec<_> = patterns.hardcoded_color_colors.find_iter(line).collect();
                for m in matches {
                    analysis.issues.push(ThemeIssue {
                        severity: ThemeSeverity::Warning,
                        category: "Hardcoded Color (Material)".to_string(),
                        file: path.to_path_buf(),
                        line: line_number,
                        code_snippet: line.to_string(),
                        detail: format!("Found direct Material color: {}", m.as_str()),
                        suggestion: "Prefer semantic colors from Theme.of(context).colorScheme"
                            .to_string(),
                    });
                }
            }
        }

        // Detect hardcoded font sizes
        if patterns.hardcoded_font_size.is_match(line) && !trimmed.starts_with("//") {
            analysis.hardcoded_fonts += 1;
            let matches: Vec<_> = patterns.hardcoded_font_size.find_iter(line).collect();
            for m in matches {
                analysis.issues.push(ThemeIssue {
                    severity: ThemeSeverity::Warning,
                    category: "Hardcoded Font Size".to_string(),
                    file: path.to_path_buf(),
                    line: line_number,
                    code_snippet: line.to_string(),
                    detail: format!("Found hardcoded font size: {}", m.as_str()),
                    suggestion: "Use Theme.of(context).textTheme.* instead of hardcoded font sizes"
                        .to_string(),
                });
            }
        }

        // Detect hardcoded padding/margins
        if patterns.hardcoded_edge_insets.is_match(line) && !trimmed.starts_with("//") {
            analysis.hardcoded_padding += 1;
            let matches: Vec<_> = patterns.hardcoded_edge_insets.find_iter(line).collect();
            for m in matches {
                analysis.issues.push(ThemeIssue {
                    severity: ThemeSeverity::Info,
                    category: "Hardcoded Padding/Margin".to_string(),
                    file: path.to_path_buf(),
                    line: line_number,
                    code_snippet: line.to_string(),
                    detail: format!("Found hardcoded EdgeInsets: {}", m.as_str()),
                    suggestion: "Consider using design tokens or theme-based spacing constants"
                        .to_string(),
                });
            }
        }

        // Detect Material color shade access (Colors.blue[700])
        if patterns.material_color_shade.is_match(line) && !trimmed.starts_with("//") {
            analysis.issues.push(ThemeIssue {
                severity: ThemeSeverity::Info,
                category: "Direct Material Shade Access".to_string(),
                file: path.to_path_buf(),
                line: line_number,
                code_snippet: line.to_string(),
                detail: "Found direct shade access on Material color".to_string(),
                suggestion: "Use Theme.of(context).colorScheme for semantic colors".to_string(),
            });
        }
    }

    Ok(analysis)
}

/// Check for dark theme support in MaterialApp
pub(super) fn check_dark_theme_support(content: &str) -> bool {
    // Look for darkTheme: in MaterialApp definitions
    content.contains("darkTheme:") && content.contains("ThemeData(")
}

/// Collect all Dart files excluding generated and build files
pub(super) fn collect_dart_files(project_path: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    for entry in WalkDir::new(project_path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();

        // Skip exclusions
        let path_str = crate::paths::slash(path);
        if path_str.contains("/.git/")
            || path_str.contains("/build/")
            || path_str.contains("/.dart_tool/")
            || path_str.contains("/packages/")
            || path_str.ends_with(".g.dart")
            || path_str.ends_with(".freezed.dart")
            || path_str.ends_with(".config.dart")
        {
            continue;
        }

        if path.extension().is_some_and(|ext| ext == "dart") {
            files.push(path.to_path_buf());
        }
    }

    Ok(files)
}

/// Main audit function
pub fn audit_theme(path: &Path) -> Result<ThemeAuditReport> {
    crate::paths::require_existing(path)?;
    let patterns = ThemePatterns::new()?;
    let dart_files = collect_dart_files(path)?;
    let total_files_scanned = dart_files.len();

    let mut all_issues = Vec::new();
    let mut total_hardcoded_colors = 0;
    let mut total_hardcoded_fonts = 0;
    let mut total_hardcoded_padding = 0;
    let mut total_theme_refs = 0;
    let mut has_dark_theme = false;

    for file_path in dart_files {
        if let Ok(content) = fs::read_to_string(&file_path) {
            // Check for dark theme support
            if !has_dark_theme && check_dark_theme_support(&content) {
                has_dark_theme = true;
            }

            // Analyze file
            if let Ok(analysis) = analyze_file(&file_path, &content, &patterns) {
                total_hardcoded_colors += analysis.hardcoded_colors;
                total_hardcoded_fonts += analysis.hardcoded_fonts;
                total_hardcoded_padding += analysis.hardcoded_padding;
                total_theme_refs += analysis.theme_refs;
                all_issues.extend(analysis.issues);
            }
        }
    }

    // Calculate consistency ratio
    let total_hardcoded = total_hardcoded_colors + total_hardcoded_fonts + total_hardcoded_padding;
    let total_theme_usage = total_theme_refs + total_hardcoded;
    let consistency_ratio = if total_theme_usage > 0 {
        total_theme_refs as f64 / total_theme_usage as f64
    } else {
        1.0
    };

    // Calculate score (0-100)
    let mut score: u32 = 100;

    // Deduct for issues
    for issue in &all_issues {
        score = score.saturating_sub(issue.severity.score_deduction());
    }

    // Deduct based on consistency ratio (if < 0.7, apply penalty)
    if consistency_ratio < 0.7 {
        let penalty = ((0.7 - consistency_ratio) * 100.0) as u32;
        score = score.saturating_sub(penalty);
    }

    // Deduct if no dark theme support (if has any theme usage)
    if !has_dark_theme && total_theme_refs > 0 {
        score = score.saturating_sub(15);
    }

    let summary = ThemeSummary {
        hardcoded_colors: total_hardcoded_colors,
        hardcoded_fonts: total_hardcoded_fonts,
        hardcoded_padding: total_hardcoded_padding,
        theme_references: total_theme_refs,
        consistency_ratio,
        has_dark_theme,
    };

    Ok(ThemeAuditReport {
        total_files_scanned,
        issues: all_issues,
        score,
        summary,
    })
}
