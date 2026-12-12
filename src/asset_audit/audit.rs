use super::*;

/// Main audit function with default configuration.
pub fn audit_assets(path: &Path) -> Result<AssetAuditReport> {
    audit_assets_with_threshold(
        path,
        AuditConfig::default().oversized_threshold_bytes / 1024,
    )
}

/// Main audit function with a custom oversized-image threshold (KB).
pub fn audit_assets_with_threshold(
    path: &Path,
    size_threshold_kb: u64,
) -> Result<AssetAuditReport> {
    crate::paths::require_dir(path)?;
    let config = AuditConfig {
        oversized_threshold_bytes: size_threshold_kb * 1024,
        ..Default::default()
    };

    // Parse pubspec.yaml for declared assets
    let declared_assets = parse_pubspec_assets(path)?;

    // Collect all image files
    let assets = collect_assets(path, &config)?;

    // Find referenced assets in code
    let referenced_assets = find_referenced_assets(path)?;

    // Compute total size
    let total_size_bytes: u64 = assets.iter().map(|(_, size)| size).sum();
    let total_assets = assets.len();

    // Separate assets by type
    let mut oversized = Vec::new();
    let mut svg_paths = Vec::new();
    let mut webp_candidates = Vec::new();

    for (path, size) in &assets {
        let path_str = path.to_string_lossy();

        if *size > config.oversized_threshold_bytes {
            oversized.push((path.clone(), *size));
        }

        if path_str.ends_with(".svg") {
            svg_paths.push(path.clone());
        }

        // Check for WebP conversion candidates
        for ext in &config.webp_conversion_candidates {
            if path_str.ends_with(ext) && *size > 50 * 1024 {
                webp_candidates.push((path.clone(), *size));
            }
        }
    }

    // Find unused assets
    let mut unused = Vec::new();
    for declared in &declared_assets {
        let mut found = false;

        // Check if declared asset is referenced
        for referenced in &referenced_assets {
            if referenced
                .to_string_lossy()
                .contains(declared.to_string_lossy().as_ref())
            {
                found = true;
                break;
            }
        }

        if !found {
            // Check if any actual file matches this declaration
            let full_path = path.join(declared);
            if full_path.exists() && full_path.is_file() {
                unused.push(
                    full_path
                        .strip_prefix(path)
                        .unwrap_or(&full_path)
                        .to_path_buf(),
                );
            }
        }
    }
    unused.extend(unused_in_declared_dirs(
        path,
        &declared_assets,
        &assets,
        &referenced_assets,
    ));

    // Find duplicates
    let duplicates = find_duplicates(path, &assets)?;

    // Check SVG optimization
    let unoptimized_svgs = check_svg_optimization(path, &svg_paths)?;

    // Build issues
    let mut issues = Vec::new();
    let mut potential_savings = 0u64;

    // Oversized images
    for (file, size) in oversized {
        let savings = (size as f64 * 0.3) as u64; // Assume 30% savings
        potential_savings += savings;
        issues.push(AssetIssue {
            severity: AssetSeverity::Warning,
            category: "Oversized".to_string(),
            file: file.clone(),
            detail: format!("{} — {} bytes", file.display(), size),
            suggestion: format!(
                "Optimize or compress this image (could save ~{} bytes)",
                savings
            ),
            savings_bytes: savings,
        });
    }

    // Unused assets
    for file in unused {
        potential_savings += fs::metadata(path.join(&file)).map(|m| m.len()).unwrap_or(0);
        issues.push(AssetIssue {
            severity: AssetSeverity::Info,
            category: "Unused".to_string(),
            file: file.clone(),
            detail: "Declared in pubspec.yaml but never referenced".to_string(),
            suggestion: "Remove from pubspec.yaml and filesystem if no longer needed".to_string(),
            savings_bytes: fs::metadata(path.join(&file)).map(|m| m.len()).unwrap_or(0),
        });
    }

    // Missing WebP alternatives
    for (file, size) in webp_candidates {
        let webp_path = file.with_extension("webp");
        if !assets.iter().any(|(p, _)| p == &webp_path) {
            let savings = (size as f64 * 0.4) as u64; // Assume 40% savings with WebP
            potential_savings += savings;
            issues.push(AssetIssue {
                severity: AssetSeverity::Warning,
                category: "No WebP Alternative".to_string(),
                file: file.clone(),
                detail: format!("{} — {} bytes (no WebP version)", file.display(), size),
                suggestion: "Convert to WebP format for better compression (~40% smaller)"
                    .to_string(),
                savings_bytes: savings,
            });
        }
    }

    // Duplicates
    for duplicate_group in duplicates {
        if duplicate_group.len() > 1 {
            if let Ok(size) = fs::metadata(path.join(&duplicate_group[0])).map(|m| m.len()) {
                let savings = size * (duplicate_group.len() - 1) as u64;
                potential_savings += savings;

                for dup_file in &duplicate_group {
                    let others = duplicate_group
                        .iter()
                        .filter(|f| *f != dup_file)
                        .map(|f| f.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    issues.push(AssetIssue {
                        severity: AssetSeverity::Info,
                        category: "Duplicate Asset".to_string(),
                        file: dup_file.clone(),
                        detail: format!("Same content as {} ({} bytes)", others, size),
                        suggestion: "Remove duplicates and use symlinks or shared reference"
                            .to_string(),
                        savings_bytes: size,
                    });
                }
            }
        }
    }

    // Unoptimized SVGs
    for (file, issues_str) in unoptimized_svgs {
        potential_savings += 500; // Minimal savings, mainly for cleanup
        issues.push(AssetIssue {
            severity: AssetSeverity::Info,
            category: "Unoptimized SVG".to_string(),
            file: file.clone(),
            detail: format!("{} — {}", file.display(), issues_str),
            suggestion: "Run through an SVG optimizer (SVGO) to remove metadata and reduce size"
                .to_string(),
            savings_bytes: 500,
        });
    }

    // Calculate score
    let mut score = 100u32;
    for issue in &issues {
        let deduction = issue.severity.score_deduction();
        score = score.saturating_sub(deduction);
    }

    Ok(AssetAuditReport {
        total_assets,
        total_size_bytes,
        issues,
        potential_savings_bytes: potential_savings,
        score,
    })
}
