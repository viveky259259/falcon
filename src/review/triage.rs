//! Review triage: turn Falcon's findings on a change into what a reviewer
//! needs — what blocks the merge, what should be fixed, how much style noise
//! there is, what to check by hand — and a verdict.
//!
//! Impact comes from each rule's own default severity, not the configured
//! one (a rule listed by name runs at Warning at most): rules that default to
//! Error catch bugs (security, lifecycle, lost errors), Warning rules catch
//! risks, Info rules are style.

use crate::config::Severity;
use crate::reporters::Issue;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// One finding as a reviewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub rule: String,
    pub message: String,
}

/// Findings grouped by impact, with a verdict.
#[derive(Debug, Clone, Serialize)]
pub struct Triage {
    pub verdict: Verdict,
    /// Bugs: security, lifecycle, lost errors. Block the merge.
    pub must_fix: Vec<Finding>,
    /// Risks: likely to cause problems later.
    pub should_fix: Vec<Finding>,
    /// Style findings, counted per rule.
    pub style: BTreeMap<String, usize>,
    /// Things static rules can't settle, to check by hand.
    pub manual_checks: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    RequestChanges,
    ApproveWithSuggestions,
    Approve,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::RequestChanges => "Request changes",
            Verdict::ApproveWithSuggestions => "Approve with suggestions",
            Verdict::Approve => "Approve",
        }
    }
}

/// A finding's impact: its rule's own default severity (Error = bug,
/// Warning = risk, Info = style), or `configured` for an unknown rule.
pub fn impact(rule: &str, configured: Severity) -> Severity {
    thread_local! {
        static DEFAULTS: HashMap<String, Severity> = default_severities();
    }
    DEFAULTS.with(|d| d.get(rule).copied().unwrap_or(configured))
}

/// Each rule's own default severity, by name.
fn default_severities() -> HashMap<String, Severity> {
    crate::rules::all_rules()
        .into_iter()
        .map(|r| (r.name().to_string(), r.default_severity()))
        .collect()
}

/// Triage `issues` found in a change. `changed_sources` are the changed
/// files' contents, used to decide which manual checks apply. Paths are
/// shown relative to `root`.
pub fn triage(issues: &[Issue], changed_sources: &[(String, String)], root: &Path) -> Triage {
    let defaults = default_severities();
    let mut seen = HashSet::new();
    let (mut must_fix, mut should_fix) = (Vec::new(), Vec::new());
    let mut style = BTreeMap::new();
    for issue in issues {
        let file = issue
            .file
            .strip_prefix(root)
            .unwrap_or(&issue.file)
            .display()
            .to_string();
        // The same rule on the same line is one finding, however reported.
        if !seen.insert((file.clone(), issue.line, issue.rule.clone())) {
            continue;
        }
        let finding = Finding {
            file,
            line: issue.line,
            rule: issue.rule.clone(),
            message: issue.message.clone(),
        };
        match defaults.get(&issue.rule).copied().unwrap_or(issue.severity) {
            Severity::Error => must_fix.push(finding),
            Severity::Warning => should_fix.push(finding),
            Severity::Info => *style.entry(issue.rule.clone()).or_insert(0) += 1,
        }
    }
    for list in [&mut must_fix, &mut should_fix] {
        list.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    }
    let verdict = if !must_fix.is_empty() {
        Verdict::RequestChanges
    } else if !should_fix.is_empty() {
        Verdict::ApproveWithSuggestions
    } else {
        Verdict::Approve
    };
    Triage {
        verdict,
        must_fix,
        should_fix,
        style,
        manual_checks: manual_checks(changed_sources),
    }
}

/// Checks a reviewer should make by hand, chosen from what the changed code
/// contains. They cover what the rules can't decide from one file.
fn manual_checks(changed_sources: &[(String, String)]) -> Vec<String> {
    let mut checks = Vec::new();
    let any = |pat: &str| changed_sources.iter().any(|(_, s)| s.contains(pat));
    let files = |pat: &str| {
        changed_sources
            .iter()
            .filter(|(_, s)| s.contains(pat))
            .map(|(f, _)| format!("`{f}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if any("extends State<") {
        checks.push(format!(
            "Each controller, subscription, timer and notifier created in a changed `State` is disposed in `dispose()` ({}).",
            files("extends State<")
        ));
    }
    if any("await ") && (any("setState(") || any("context")) {
        checks.push("After every `await`, code that calls `setState` or uses `context` checks `mounted` first.".into());
    }
    if any("http") || any("HttpClient") || any("dio") {
        checks.push("Network failures are shown to the user and retried or cached, not swallowed; nothing secret is logged.".into());
    }
    if any("SharedPreferences") || any("File(") {
        checks.push(
            "Stored data has a migration path, and nothing sensitive is stored in plain text."
                .into(),
        );
    }
    if !changed_sources.is_empty() {
        checks.push(
            "The changed behaviour has a test, and it was run (widget or integration test).".into(),
        );
    }
    checks
}

/// The triage as a Markdown review, ready to post on a pull request.
pub fn to_markdown(t: &Triage) -> String {
    let mut out = String::new();
    let style_total: usize = t.style.values().sum();
    out.push_str(&format!(
        "## Falcon review: {}\n\n{} must fix · {} should fix · {} style\n\n",
        t.verdict.label(),
        t.must_fix.len(),
        t.should_fix.len(),
        style_total
    ));
    let section = |out: &mut String, title: &str, list: &[Finding]| {
        if list.is_empty() {
            return;
        }
        out.push_str(&format!("### {title}\n\n"));
        for f in list {
            out.push_str(&format!(
                "- **{}:{}** `{}` — {}\n",
                f.file, f.line, f.rule, f.message
            ));
        }
        out.push('\n');
    };
    section(&mut out, "Must fix", &t.must_fix);
    section(&mut out, "Should fix", &t.should_fix);
    if !t.style.is_empty() {
        out.push_str("### Style\n\n");
        let counts: Vec<String> = t.style.iter().map(|(r, n)| format!("`{r}` ×{n}")).collect();
        out.push_str(&counts.join(", "));
        out.push_str("\n\n");
    }
    if !t.manual_checks.is_empty() {
        out.push_str("### Check by hand\n\n");
        for c in &t.manual_checks {
            out.push_str(&format!("- [ ] {c}\n"));
        }
        out.push('\n');
    }
    out.push_str(
        "_Falcon review: bugs block the merge, risks are worth fixing, style is counted._\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn issue(rule: &str, line: usize) -> Issue {
        Issue {
            rule: rule.into(),
            message: format!("{rule} here"),
            severity: Severity::Warning,
            file: PathBuf::from("/repo/lib/main.dart"),
            line,
            column: 1,
        }
    }

    #[test]
    fn impact_follows_each_rules_own_default_severity() {
        let issues = [
            issue("avoid-hardcoded-credentials", 54),
            issue("set-state-after-dispose", 48),
            issue("avoid-long-functions", 10),
            issue("prefer-correct-identifier-length", 3),
            issue("prefer-correct-identifier-length", 4),
        ];
        let t = triage(&issues, &[], Path::new("/repo"));
        assert_eq!(t.verdict, Verdict::RequestChanges);
        let must: Vec<_> = t.must_fix.iter().map(|f| f.rule.as_str()).collect();
        assert_eq!(
            must,
            ["set-state-after-dispose", "avoid-hardcoded-credentials"],
            "sorted by line"
        );
        assert_eq!(t.must_fix[0].file, "lib/main.dart");
        assert_eq!(t.style.get("prefer-correct-identifier-length"), Some(&2));
    }

    #[test]
    fn duplicates_collapse_and_verdicts_step_down() {
        let dup = [
            issue("avoid-long-functions", 10),
            issue("avoid-long-functions", 10),
        ];
        let t = triage(&dup, &[], Path::new("/repo"));
        assert_eq!(t.should_fix.len(), 1);
        assert_eq!(t.verdict, Verdict::ApproveWithSuggestions);
        assert_eq!(
            triage(&[], &[], Path::new("/repo")).verdict,
            Verdict::Approve
        );
    }

    #[test]
    fn manual_checks_follow_the_changed_code() {
        let src =
            "class _S extends State<W> { Future<void> f() async { await g(); setState(() {}); } }";
        let t = triage(
            &[],
            &[("lib/a.dart".into(), src.into())],
            Path::new("/repo"),
        );
        assert!(t
            .manual_checks
            .iter()
            .any(|c| c.contains("dispose()") && c.contains("lib/a.dart")));
        assert!(t.manual_checks.iter().any(|c| c.contains("mounted")));
        assert!(t.manual_checks.iter().any(|c| c.contains("test")));
        assert!(!t.manual_checks.iter().any(|c| c.contains("Network")));
        let md = to_markdown(&t);
        assert!(md.starts_with("## Falcon review: Approve"));
        assert!(md.contains("- [ ] "));
    }
}
