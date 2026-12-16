use super::*;

/// Parse pubspec.yaml to extract asset declarations
pub(super) fn parse_pubspec_assets(project_path: &Path) -> Result<HashSet<PathBuf>> {
    let pubspec_path = project_path.join("pubspec.yaml");
    let mut assets = HashSet::new();

    if !pubspec_path.exists() {
        return Ok(assets);
    }

    let content = fs::read_to_string(&pubspec_path)?;
    let lines = content.lines().collect::<Vec<_>>();

    let mut in_assets_section = false;
    for line in lines {
        let trimmed = line.trim();

        // Detect flutter.assets section
        if trimmed.starts_with("flutter:") {
            in_assets_section = false;
        } else if trimmed.starts_with("assets:") && !in_assets_section {
            in_assets_section = true;
            continue;
        }

        if in_assets_section {
            // End of assets section (next non-asset line)
            if !trimmed.is_empty() && !trimmed.starts_with('-') && !trimmed.starts_with('#') {
                break;
            }

            // Parse asset lines (format: "  - assets/path/")
            if trimmed.starts_with('-') {
                let asset = trimmed.strip_prefix('-').unwrap_or("").trim();
                if !asset.is_empty() {
                    assets.insert(PathBuf::from(asset));
                }
            }
        }
    }

    Ok(assets)
}

/// Collect all asset files from the project
pub(super) fn collect_assets(
    project_path: &Path,
    config: &AuditConfig,
) -> Result<Vec<(PathBuf, u64)>> {
    let mut assets = Vec::new();
    let asset_exts = config
        .image_extensions
        .iter()
        .map(|s| s.to_lowercase())
        .collect::<HashSet<_>>();

    for entry in WalkDir::new(project_path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();

        // Skip common exclusions
        let path_str = crate::paths::slash(path);
        if ["/.git/", "/build/", "/.dart_tool/", "/packages/"]
            .iter()
            .any(|excl| path_str.contains(excl))
        {
            continue;
        }

        if let Some(ext) = path.extension() {
            if let Some(ext_str) = ext.to_str() {
                if asset_exts.contains(&ext_str.to_lowercase()) {
                    if let Ok(metadata) = fs::metadata(path) {
                        let relative_path = path
                            .strip_prefix(project_path)
                            .unwrap_or(path)
                            .to_path_buf();
                        assets.push((relative_path, metadata.len()));
                    }
                }
            }
        }
    }

    Ok(assets)
}

/// Find assets referenced in Dart source code
pub(super) fn find_referenced_assets(project_path: &Path) -> Result<HashSet<PathBuf>> {
    let mut referenced = HashSet::new();

    for entry in WalkDir::new(project_path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();

        // Only check Dart files
        if path.extension().is_none_or(|ext| ext != "dart") {
            continue;
        }

        if let Ok(content) = fs::read_to_string(path) {
            // Simple pattern matching for asset references
            // Matches: 'assets/...', "assets/...", Image.asset('assets/...')
            for line in content.lines() {
                // Skip comments
                if line.trim().starts_with("//") {
                    continue;
                }

                // Extract string literals with 'assets' paths
                extract_asset_references(line, &mut referenced);
            }
        }
    }

    Ok(referenced)
}

/// Extract asset paths from a code line
pub(super) fn extract_asset_references(line: &str, referenced: &mut HashSet<PathBuf>) {
    // Match patterns like 'assets/...' or "assets/..."
    let mut in_single_quote = false;
    let mut in_double_quote = false;
    let mut current_str = String::new();
    let mut escape_next = false;

    for ch in line.chars() {
        if escape_next {
            escape_next = false;
            if in_single_quote || in_double_quote {
                current_str.push(ch);
            }
            continue;
        }

        match ch {
            '\\' if in_single_quote || in_double_quote => {
                escape_next = true;
            }
            '\'' if !in_double_quote => {
                if in_single_quote {
                    if current_str.starts_with("assets/") {
                        referenced.insert(PathBuf::from(current_str.clone()));
                    }
                    current_str.clear();
                }
                in_single_quote = !in_single_quote;
            }
            '"' if !in_single_quote => {
                if in_double_quote {
                    if current_str.starts_with("assets/") {
                        referenced.insert(PathBuf::from(current_str.clone()));
                    }
                    current_str.clear();
                }
                in_double_quote = !in_double_quote;
            }
            _ if in_single_quote || in_double_quote => {
                current_str.push(ch);
            }
            _ => {}
        }
    }
}

/// Hash a file's whole content for duplicate detection.
///
/// Hashing only a prefix made files that share a header (PNG/JPEG headers,
/// padding) look identical.
pub(super) fn compute_file_hash(path: &Path) -> Result<u64> {
    let bytes = fs::read(path)?;
    Ok(bytes.iter().fold(0u64, |hash, &byte| {
        hash.wrapping_mul(31).wrapping_add(byte as u64)
    }))
}

/// Find duplicate assets by content hash
pub(super) fn find_duplicates(
    project_path: &Path,
    assets: &[(PathBuf, u64)],
) -> Result<Vec<Vec<PathBuf>>> {
    let mut hash_map: HashMap<(u64, u64), Vec<PathBuf>> = HashMap::new();

    for (path, size) in assets {
        let full_path = project_path.join(path);
        if let Ok(hash) = compute_file_hash(&full_path) {
            hash_map
                .entry((*size, hash))
                .or_default()
                .push(path.clone());
        }
    }

    let mut duplicates: Vec<Vec<PathBuf>> = hash_map
        .into_values()
        .filter(|group| group.len() > 1)
        .map(|mut group| {
            group.sort();
            group
        })
        .collect();
    duplicates.sort();

    Ok(duplicates)
}

/// Check for unoptimized SVGs
pub(super) fn check_svg_optimization(
    project_path: &Path,
    svg_paths: &[PathBuf],
) -> Result<Vec<(PathBuf, String)>> {
    let mut unoptimized = Vec::new();

    for path in svg_paths {
        let full_path = project_path.join(path);
        if let Ok(content) = fs::read_to_string(&full_path) {
            let mut issues = Vec::new();

            if content.contains("<defs>") || content.contains("<font") {
                issues.push("Contains embedded fonts or defs".to_string());
            }

            if content.contains("<?xml") && content.len() > 500 {
                issues.push("May contain unnecessary metadata".to_string());
            }

            if content.contains("DOCTYPE") {
                issues.push("Contains DOCTYPE declaration".to_string());
            }

            if !issues.is_empty() {
                unoptimized.push((path.clone(), issues.join(", ")));
            }
        }
    }

    Ok(unoptimized)
}

/// Files directly inside a declared asset directory (`- assets/images/`) that no
/// Dart string references. Flutter bundles only the directory's own files, not
/// its subdirectories, so nested files are left alone.
pub(super) fn unused_in_declared_dirs(
    project_path: &Path,
    declared: &HashSet<PathBuf>,
    assets: &[(PathBuf, u64)],
    referenced: &HashSet<PathBuf>,
) -> Vec<PathBuf> {
    // A directory whose paths are built at runtime may use any of its files, so
    // it is never reported: through interpolation ('assets/img/$name.png') or
    // concatenation of a partial path ('assets/img/' + name, 'assets/img/icon_'
    // + name), i.e. any string under it that is not an existing file.
    let dynamic = |dir: &Path| {
        referenced.iter().any(|r| {
            r.starts_with(dir)
                && (r.to_string_lossy().contains('$') || !project_path.join(r).is_file())
        })
    };
    let dirs: Vec<&PathBuf> = declared
        .iter()
        .filter(|d| project_path.join(d).is_dir() && !dynamic(d))
        .collect();
    let mut unused: Vec<PathBuf> = assets
        .iter()
        .map(|(file, _)| file)
        .filter(|file| {
            file.parent()
                .is_some_and(|parent| dirs.iter().any(|d| parent == d.as_path()))
        })
        .filter(|file| !declared.contains(*file) && !referenced.contains(*file))
        .cloned()
        .collect();
    unused.sort();
    unused
}
