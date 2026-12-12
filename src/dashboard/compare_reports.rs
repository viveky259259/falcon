use super::snapshot::AnalysisSnapshot;

mod branches;
mod html;
mod print;

pub use branches::{compare_branches, list_history};
pub use html::generate_html_comparison;
pub use print::print_comparison;

pub struct ComparisonResult {
    pub run1: AnalysisSnapshot,
    pub run2: AnalysisSnapshot,
    pub deltas: Deltas,
}

pub struct Deltas {
    pub files: Delta<usize>,
    pub lines: Delta<usize>,
    pub health: Delta<f64>,
    pub errors: Delta<usize>,
    pub warnings: Delta<usize>,
    pub info: Delta<usize>,
    pub total_issues: Delta<usize>,
    pub avg_cc: Delta<f64>,
    pub max_cc: Delta<u32>,
    pub avg_mi: Delta<f64>,
    pub god_files: Delta<usize>,
    pub rules_added: Vec<(String, usize)>,
    pub rules_removed: Vec<(String, usize)>,
    pub rules_changed: Vec<(String, i64)>,
}

pub struct Delta<T> {
    pub before: T,
    pub after: T,
}

impl Delta<usize> {
    fn diff(&self) -> i64 {
        self.after as i64 - self.before as i64
    }
}

impl Delta<f64> {
    fn diff(&self) -> f64 {
        self.after - self.before
    }
}

impl Delta<u32> {
    fn diff(&self) -> i64 {
        self.after as i64 - self.before as i64
    }
}

pub fn compare_snapshots(run1: &AnalysisSnapshot, run2: &AnalysisSnapshot) -> ComparisonResult {
    let mut rules_added = Vec::new();
    let mut rules_removed = Vec::new();
    let mut rules_changed = Vec::new();

    for (rule, &count2) in &run2.rule_counts {
        match run1.rule_counts.get(rule) {
            Some(&count1) if count1 != count2 => {
                rules_changed.push((rule.clone(), count2 as i64 - count1 as i64));
            }
            None => {
                rules_added.push((rule.clone(), count2));
            }
            _ => {}
        }
    }
    for (rule, &count1) in &run1.rule_counts {
        if !run2.rule_counts.contains_key(rule) {
            rules_removed.push((rule.clone(), count1));
        }
    }

    rules_changed.sort_by_key(|e| std::cmp::Reverse(e.1.abs()));
    rules_added.sort_by_key(|e| std::cmp::Reverse(e.1));
    rules_removed.sort_by_key(|e| std::cmp::Reverse(e.1));

    ComparisonResult {
        run1: run1.clone(),
        run2: run2.clone(),
        deltas: Deltas {
            files: Delta {
                before: run1.file_count,
                after: run2.file_count,
            },
            lines: Delta {
                before: run1.total_lines,
                after: run2.total_lines,
            },
            health: Delta {
                before: run1.health_score,
                after: run2.health_score,
            },
            errors: Delta {
                before: run1.issues.errors,
                after: run2.issues.errors,
            },
            warnings: Delta {
                before: run1.issues.warnings,
                after: run2.issues.warnings,
            },
            info: Delta {
                before: run1.issues.info,
                after: run2.issues.info,
            },
            total_issues: Delta {
                before: run1.issues.total,
                after: run2.issues.total,
            },
            avg_cc: Delta {
                before: run1.metrics_summary.avg_cyclomatic,
                after: run2.metrics_summary.avg_cyclomatic,
            },
            max_cc: Delta {
                before: run1.metrics_summary.max_cyclomatic,
                after: run2.metrics_summary.max_cyclomatic,
            },
            avg_mi: Delta {
                before: run1.metrics_summary.avg_maintainability,
                after: run2.metrics_summary.avg_maintainability,
            },
            god_files: Delta {
                before: run1.metrics_summary.god_file_count,
                after: run2.metrics_summary.god_file_count,
            },
            rules_added,
            rules_removed,
            rules_changed,
        },
    }
}

fn is_negligible(diff: f64) -> bool {
    diff.abs() < 0.5 || format!("{:.0}", diff) == "0" || format!("{:.0}", diff) == "-0"
}
