use super::*;

pub(super) fn analyze_file(path: &Path, content: &str) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();
    let lines: Vec<&str> = content.lines().collect();

    // Check 1: Missing AnimationController disposal
    issues.extend(check_missing_disposal(path, &lines));

    // Check 2: setState inside animation listener
    issues.extend(check_setstate_in_listener(path, &lines));

    // Check 3: Heavy computation in animation callbacks
    issues.extend(check_heavy_computation_in_callbacks(path, &lines));

    // Check 4: Implicit animation overuse (duration issues)
    issues.extend(check_implicit_animation_duration(path, &lines));

    // Check 5: Chained .then() on animations
    issues.extend(check_chained_animation_then(path, &lines));

    // Check 6: Missing vsync
    issues.extend(check_missing_vsync(path, &lines));

    // Check 7: Tween used without animation
    issues.extend(check_tween_without_animate(path, &lines));

    // Check 8: Large widget trees in AnimatedBuilder
    issues.extend(check_large_animated_builder(path, &lines));

    issues
}

pub(super) fn check_missing_disposal(path: &Path, lines: &[&str]) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("AnimationController(") {
            // Check if we're inside a class definition
            let class_start = find_class_start(lines, idx);
            if let Some(class_end) = find_class_end(lines, class_start) {
                // Exclude comment lines so that comments mentioning dispose() don't suppress the issue
                let class_code: String = lines[class_start..=class_end]
                    .iter()
                    .filter(|l| !l.trim().starts_with("//"))
                    .copied()
                    .collect::<Vec<_>>()
                    .join("\n");
                // Flag only when there is NO dispose() call at all in the class
                if !class_code.contains("dispose()") && !class_code.contains(".dispose()") {
                    issues.push(AnimationIssue {
                        severity: AnimSeverity::Error,
                        category: "Missing AnimationController disposal",
                        file: path.to_path_buf(),
                        line: idx + 1,
                        snippet: line.trim().to_string(),
                        detail: "AnimationController created but no dispose() found in class"
                            .to_string(),
                        suggestion: "Add a dispose() method that calls controller.dispose() and super.dispose()"
                            .to_string(),
                    });
                }
            }
        }
    }

    issues
}

pub(super) fn check_setstate_in_listener(path: &Path, lines: &[&str]) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("addListener(") {
            // Look within next 5 lines for setState
            let search_end = (idx + 5).min(lines.len());
            let has_setstate = lines[idx..search_end]
                .iter()
                .any(|l| l.contains("setState("));

            if has_setstate {
                issues.push(AnimationIssue {
                    severity: AnimSeverity::Error,
                    category: "setState inside animation listener",
                    file: path.to_path_buf(),
                    line: idx + 1,
                    snippet: line.trim().to_string(),
                    detail: "setState called inside addListener causes full widget rebuild on every frame"
                        .to_string(),
                    suggestion: "Use AnimatedBuilder or AnimationBuilder instead of setState in listeners"
                        .to_string(),
                });
            }
        }
    }

    issues
}

pub(super) fn check_heavy_computation_in_callbacks(
    path: &Path,
    lines: &[&str],
) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("addListener(") {
            let search_end = (idx + 5).min(lines.len());
            let callback_section = lines[idx..search_end].join("\n");

            if callback_section.contains("http.") || callback_section.contains("http.get") {
                issues.push(AnimationIssue {
                    severity: AnimSeverity::Error,
                    category: "Heavy computation in animation callbacks",
                    file: path.to_path_buf(),
                    line: idx + 1,
                    snippet: line.trim().to_string(),
                    detail: "Network call detected inside animation listener callback".to_string(),
                    suggestion:
                        "Move network calls outside animation listeners; fetch data before animation"
                            .to_string(),
                });
            }

            if callback_section.contains("Future.delayed") {
                issues.push(AnimationIssue {
                    severity: AnimSeverity::Warning,
                    category: "Heavy computation in animation callbacks",
                    file: path.to_path_buf(),
                    line: idx + 1,
                    snippet: line.trim().to_string(),
                    detail: "Future.delayed found in animation callback".to_string(),
                    suggestion: "Avoid async delays inside animation listeners for smooth 60fps"
                        .to_string(),
                });
            }
        }
    }

    issues
}

pub(super) fn check_implicit_animation_duration(
    path: &Path,
    lines: &[&str],
) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("AnimatedContainer(") || line.contains("AnimatedOpacity(") {
            // Read the duration from this widget's own argument list only, so a
            // neighbouring widget's duration is never attributed to it.
            let animation_block = widget_arguments(lines, idx);

            if let Some(duration_str) = extract_duration_ms(&animation_block) {
                if duration_str < 100 {
                    issues.push(AnimationIssue {
                        severity: AnimSeverity::Info,
                        category: "Implicit animation overuse",
                        file: path.to_path_buf(),
                        line: idx + 1,
                        snippet: line.trim().to_string(),
                        detail: format!(
                            "Animation duration is {}ms — too fast to see smoothly",
                            duration_str
                        ),
                        suggestion: "Increase duration to at least 100ms for perceptible animation"
                            .to_string(),
                    });
                } else if duration_str > 2000 {
                    issues.push(AnimationIssue {
                        severity: AnimSeverity::Warning,
                        category: "Implicit animation overuse",
                        file: path.to_path_buf(),
                        line: idx + 1,
                        snippet: line.trim().to_string(),
                        detail: format!(
                            "Animation duration is {}ms — too slow, poor UX",
                            duration_str
                        ),
                        suggestion: "Reduce duration to 200-2000ms range for better UX".to_string(),
                    });
                }
            }
        }
    }

    issues
}

pub(super) fn check_chained_animation_then(path: &Path, lines: &[&str]) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains(".forward().then(") {
            issues.push(AnimationIssue {
                severity: AnimSeverity::Warning,
                category: "Chained .then() on animations",
                file: path.to_path_buf(),
                line: idx + 1,
                snippet: line.trim().to_string(),
                detail: "Using .forward().then(...) instead of AnimationController.repeat()"
                    .to_string(),
                suggestion:
                    "Use controller.repeat(reverse: true) or Sequence for cleaner animation chains"
                        .to_string(),
            });
        }
    }

    issues
}

pub(super) fn check_missing_vsync(path: &Path, lines: &[&str]) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("AnimationController(") {
            let search_end = (idx + 5).min(lines.len());
            let controller_block = lines[idx..search_end].join("\n");

            if !controller_block.contains("vsync:") {
                issues.push(AnimationIssue {
                    severity: AnimSeverity::Error,
                    category: "Missing vsync",
                    file: path.to_path_buf(),
                    line: idx + 1,
                    snippet: line.trim().to_string(),
                    detail: "AnimationController without vsync leads to battery drain".to_string(),
                    suggestion: "Add 'vsync: this' to AnimationController constructor".to_string(),
                });
            }
        }
    }

    issues
}

pub(super) fn check_tween_without_animate(path: &Path, lines: &[&str]) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("Tween<") && line.contains("(begin:") {
            // Check if this Tween is followed by .animate() in next few lines
            let search_end = (idx + 3).min(lines.len());
            let tween_block = lines[idx..search_end].join(" ");

            if !tween_block.contains(".animate(") {
                issues.push(AnimationIssue {
                    severity: AnimSeverity::Warning,
                    category: "Tween used without animation",
                    file: path.to_path_buf(),
                    line: idx + 1,
                    snippet: line.trim().to_string(),
                    detail: "Tween created but .animate() not called on it".to_string(),
                    suggestion: "Chain .animate(controller) to the Tween".to_string(),
                });
            }
        }
    }

    issues
}

pub(super) fn check_large_animated_builder(path: &Path, lines: &[&str]) -> Vec<AnimationIssue> {
    let mut issues = Vec::new();

    for (idx, line) in lines.iter().enumerate() {
        if line.contains("AnimatedBuilder(") {
            // Find builder: parameter
            if let Some(builder_start) = find_builder_start(lines, idx) {
                if let Some(builder_end) = find_builder_end(lines, builder_start) {
                    let builder_size = builder_end - builder_start;
                    if builder_size > 20 {
                        issues.push(AnimationIssue {
                            severity: AnimSeverity::Warning,
                            category: "Large widget trees rebuilt by animation",
                            file: path.to_path_buf(),
                            line: idx + 1,
                            snippet: line.trim().to_string(),
                            detail: format!(
                                "AnimatedBuilder builder callback spans {} lines",
                                builder_size
                            ),
                            suggestion:
                                "Extract large builder callbacks into separate widget classes to optimize rebuilds"
                                    .to_string(),
                        });
                    }
                }
            }
        }
    }

    issues
}

pub(super) fn extract_duration_ms(block: &str) -> Option<u32> {
    let start = block.find("duration:")?;
    let rest = &block[start..];
    let open = rest.find("Duration(")? + "Duration(".len();
    let close = rest[open..].find(')')? + open;
    let mut total: u64 = 0;
    let mut found = false;
    for part in rest[open..close].split(',') {
        let Some((unit, value)) = part.split_once(':') else {
            continue;
        };
        let Ok(value) = value.trim().parse::<u64>() else {
            continue;
        };
        let factor = match unit.trim() {
            "milliseconds" => 1,
            "seconds" => 1_000,
            "minutes" => 60_000,
            _ => continue,
        };
        total += value * factor;
        found = true;
    }
    found.then(|| total.min(u32::MAX as u64) as u32)
}

/// Text of the first `AnimatedContainer(...)`/`AnimatedOpacity(...)` call that
/// starts on `lines[idx]`, up to its balanced closing parenthesis. Reads at
/// most 40 lines, so an unbalanced call cannot swallow the rest of the file.
pub(super) fn widget_arguments(lines: &[&str], idx: usize) -> String {
    let line = lines[idx];
    let start = ["AnimatedContainer(", "AnimatedOpacity("]
        .iter()
        .filter_map(|w| line.find(w))
        .min()
        .unwrap_or(0);
    let end = (idx + 40).min(lines.len());
    let mut out = String::new();
    let mut depth = 0i32;
    for (n, text) in lines[idx..end].iter().enumerate() {
        let text = if n == 0 { &text[start..] } else { text };
        for ch in text.chars() {
            out.push(ch);
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return out;
                    }
                }
                _ => {}
            }
        }
        out.push('\n');
    }
    out
}

pub(super) fn find_class_start(lines: &[&str], from_idx: usize) -> usize {
    for i in (0..=from_idx).rev() {
        if lines[i].contains("class ") {
            return i;
        }
    }
    0
}

pub(super) fn find_class_end(lines: &[&str], from_idx: usize) -> Option<usize> {
    let mut brace_count = 0;
    let mut found_opening = false;

    for (i, line) in lines.iter().enumerate().skip(from_idx) {
        for ch in line.chars() {
            if ch == '{' {
                found_opening = true;
                brace_count += 1;
            } else if ch == '}' {
                brace_count -= 1;
                if found_opening && brace_count == 0 {
                    return Some(i);
                }
            }
        }
    }
    None
}

pub(super) fn find_builder_start(lines: &[&str], from_idx: usize) -> Option<usize> {
    (from_idx..lines.len().min(from_idx + 20)).find(|&i| lines[i].contains("builder:"))
}

pub(super) fn find_builder_end(lines: &[&str], from_idx: usize) -> Option<usize> {
    let mut paren_count = 0;
    let mut found_opening = false;

    for (i, line) in lines.iter().enumerate().skip(from_idx) {
        for ch in line.chars() {
            if ch == '(' {
                found_opening = true;
                paren_count += 1;
            } else if ch == ')' {
                paren_count -= 1;
                if found_opening && paren_count == 0 {
                    return Some(i);
                }
            }
        }
    }
    None
}
