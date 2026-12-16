use crate::reporters::Issue;
use colored::Colorize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FixSuggestion {
    pub rule: String,
    pub file: PathBuf,
    pub line: usize,
    pub original: String,
    pub replacement: String,
    pub description: String,
    pub auto_fixable: bool,
}

pub fn generate_fixes(issues: &[Issue], _project_root: &Path) -> Vec<FixSuggestion> {
    use super::syntax_fixes::{fixes_for_issue, non_overlapping};
    let mut by_file: HashMap<&PathBuf, Vec<&Issue>> = HashMap::new();
    for issue in issues {
        by_file.entry(&issue.file).or_default().push(issue);
    }
    let mut suggestions = Vec::new();
    for (file, issues) in by_file {
        let Ok(source) = std::fs::read_to_string(file) else {
            continue;
        };
        let edits = non_overlapping(
            issues
                .iter()
                .flat_map(|issue| fixes_for_issue(&source, &issue.rule, issue.line, issue.column))
                .collect(),
        );
        // Group edits that touch the same source lines so every edit survives.
        let mut groups: Vec<(usize, usize, Vec<super::syntax_fixes::SyntaxFix>)> = Vec::new();
        for edit in edits {
            let start = source[..edit.range.start]
                .rfind('\n')
                .map_or(0, |offset| offset + 1);
            let end = source[edit.range.end..]
                .find('\n')
                .map_or(source.len(), |offset| edit.range.end + offset);
            if let Some(group) = groups.last_mut().filter(|group| group.1 >= start) {
                group.1 = group.1.max(end);
                group.2.push(edit);
            } else {
                groups.push((start, end, vec![edit]));
            }
        }
        for (start, end, edits) in groups {
            let original = source[start..end].to_string();
            let mut replacement = original.clone();
            for edit in edits.iter().rev() {
                replacement.replace_range(
                    edit.range.start - start..edit.range.end - start,
                    &edit.replacement,
                );
            }
            suggestions.push(FixSuggestion {
                rule: edits[0].rule.clone(),
                file: file.clone(),
                line: source[..start]
                    .bytes()
                    .filter(|byte| *byte == b'\n')
                    .count()
                    + 1,
                original,
                replacement,
                description: "Apply syntax-bounded fixes.".into(),
                auto_fixable: true,
            });
        }
    }
    suggestions
}

pub fn preview_fixes(fixes: &[FixSuggestion]) {
    if fixes.is_empty() {
        println!("  {} No auto-fixable issues found.", "✓".green().bold());
        return;
    }

    let fixable: Vec<_> = fixes.iter().filter(|f| f.auto_fixable).collect();
    let manual: Vec<_> = fixes.iter().filter(|f| !f.auto_fixable).collect();

    println!();
    println!(
        "  {} {} auto-fixable issue(s), {} require manual review",
        "falcon fix".bright_cyan().bold(),
        fixable.len(),
        manual.len()
    );
    println!();

    let mut by_file: HashMap<&PathBuf, Vec<&&FixSuggestion>> = HashMap::new();
    for fix in &fixable {
        by_file.entry(&fix.file).or_default().push(fix);
    }

    for (file, file_fixes) in &by_file {
        let rel = file.file_name().and_then(|f| f.to_str()).unwrap_or("?");
        println!(
            "  {} ({} fixes)",
            rel.bright_white().bold(),
            file_fixes.len()
        );

        for fix in file_fixes {
            println!(
                "    {} L{}: {}",
                fix.rule.bright_yellow(),
                fix.line,
                fix.description
            );
            println!("      {} {}", "-".red(), fix.original.trim().dimmed());
            println!(
                "      {} {}",
                "+".green(),
                fix.replacement.trim().bright_green()
            );
        }
        println!();
    }
}

pub fn apply_fixes(fixes: &[FixSuggestion]) -> usize {
    let mut by_file: HashMap<&PathBuf, Vec<&FixSuggestion>> = HashMap::new();
    for fix in fixes.iter().filter(|fix| fix.auto_fixable) {
        by_file.entry(&fix.file).or_default().push(fix);
    }
    let mut applied = 0;
    for (file, mut fixes) in by_file {
        fixes.sort_by_key(|fix| std::cmp::Reverse(fix.line));
        let Ok(mut source) = std::fs::read_to_string(file) else {
            continue;
        };
        let mut changed = 0;
        for fix in fixes {
            let offset = if fix.line == 1 {
                Some(0)
            } else {
                source
                    .match_indices('\n')
                    .nth(fix.line.saturating_sub(2))
                    .map(|(offset, _)| offset + 1)
            };
            let Some(offset) = offset else {
                continue;
            };
            if !source[offset..].starts_with(&fix.original) {
                continue;
            }
            source.replace_range(offset..offset + fix.original.len(), &fix.replacement);
            changed += 1;
        }
        if changed == 0 {
            continue;
        }
        match std::fs::write(file, source) {
            Ok(()) => applied += changed,
            Err(error) => log::error!("Could not apply fixes to {}: {}", file.display(), error),
        }
    }
    applied
}

#[cfg(test)]
mod tests;
