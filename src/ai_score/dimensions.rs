//! The six scored dimensions of the AI Code Quality Score.
//!
//! Each `score_*` function lists what it found and, when its penalty is above
//! zero, one cost line saying what the penalty was, what produced it, the rule
//! behind it and roughly what it took off the overall score:
//!
//! `-45: 3 empty catch at 8 + 7 unawaited future at 3 points each, no cap; about -11 overall at 25% weight`

use super::{
    DimensionScore, IssueCounts, WEIGHT_COMPLEXITY, WEIGHT_CONVENTION, WEIGHT_ERROR_HANDLING,
    WEIGHT_RESOURCE_SAFETY, WEIGHT_SECURITY, WEIGHT_TYPE_SAFETY,
};

// Style-level findings are scored per issue per file and capped, so a large
// codebase is not marked down just for its size, and so style alone cannot
// outweigh correctness dimensions (error handling, resource safety).

/// Points per `dynamic` per file, and the most `dynamic` can take off type safety.
const DYNAMIC_POINTS: f64 = 15.0;
const DYNAMIC_CAP: f64 = 30.0;
/// Points per long function per file.
const LONG_FUNCTION_POINTS: f64 = 8.0;
/// Points per nested conditional, long parameter list or deep widget tree per file.
const STRUCTURAL_POINTS: f64 = 25.0;
/// The most complexity findings can take off the complexity dimension.
const COMPLEXITY_CAP: f64 = 40.0;

/// The cost line for a dimension whose findings took `raw_penalty` points, or
/// `None` when they took nothing. A dimension cannot fall below 0, so the
/// penalty shown is at most 100; `weight` turns it into overall points.
fn cost_line(raw_penalty: u32, cause: &str, weight: f64) -> Option<String> {
    if raw_penalty == 0 {
        return None;
    }
    let penalty = raw_penalty.min(100);
    let floored = if raw_penalty > 100 {
        format!(" ({raw_penalty} before the dimension floors at 0)")
    } else {
        String::new()
    };
    let overall = (penalty as f64 * weight).round() as u32;
    let effect = if overall == 0 {
        "under 1 point overall".to_string()
    } else {
        format!("about -{overall} overall")
    };
    let pct = (weight * 100.0).round() as u32;
    Some(format!(
        "-{penalty}: {cause}{floored}; {effect} at {pct}% weight"
    ))
}

/// `3 empty catch at 8 + 7 unawaited future at 3`, skipping zero counts.
fn per_issue_terms(terms: &[(usize, &str, usize)]) -> String {
    terms
        .iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, label, points)| format!("{count} {label} at {points}"))
        .collect::<Vec<_>>()
        .join(" + ")
}

fn ratio(count: usize, file_count: usize) -> f64 {
    if file_count > 0 {
        count as f64 / file_count as f64
    } else {
        0.0
    }
}

fn finish(score_penalty: u32, mut findings: Vec<String>, cost: Option<String>) -> DimensionScore {
    findings.extend(cost);
    DimensionScore::new(100u32.saturating_sub(score_penalty), findings)
}

pub(super) fn score_resource_safety(ic: &IssueCounts) -> DimensionScore {
    let mut findings = Vec::new();

    let dispose_count = ic.get("ensure-dispose-lifecycle");
    let stream_count = ic.get("ensure-stream-subscription-cancel");

    if dispose_count > 0 {
        findings.push(format!(
            "{} undisposed controllers/FocusNodes",
            dispose_count
        ));
    }
    if stream_count > 0 {
        findings.push(format!("{} uncancelled stream subscriptions", stream_count));
    }

    let penalty = ((dispose_count + stream_count) * 5) as u32;
    let terms = per_issue_terms(&[
        (dispose_count, "undisposed", 5),
        (stream_count, "uncancelled subscription", 5),
    ]);
    let cause = format!("{terms} points each, no cap");
    let cost = cost_line(penalty, &cause, WEIGHT_RESOURCE_SAFETY);
    finish(penalty, findings, cost)
}

pub(super) fn score_error_handling(ic: &IssueCounts) -> DimensionScore {
    let mut findings = Vec::new();

    let empty_catch = ic.get("avoid-empty-catch");
    let unawaited = ic.get("avoid-unawaited-futures");
    let generic_catch = ic.get("prefer-specific-catch-type");
    let throw_in_catch = ic.get("avoid-throw-in-catch-block");

    if empty_catch > 0 {
        findings.push(format!("{} empty catch blocks", empty_catch));
    }
    if unawaited > 0 {
        findings.push(format!("{} unawaited futures", unawaited));
    }
    if generic_catch > 0 {
        findings.push(format!("{} generic catch clauses", generic_catch));
    }
    if throw_in_catch > 0 {
        findings.push(format!("{} throw-in-catch violations", throw_in_catch));
    }

    let penalty = (empty_catch * 8 + unawaited * 3 + generic_catch * 2 + throw_in_catch * 4) as u32;
    let terms = per_issue_terms(&[
        (empty_catch, "empty catch", 8),
        (unawaited, "unawaited future", 3),
        (generic_catch, "generic catch", 2),
        (throw_in_catch, "throw-in-catch", 4),
    ]);
    let cause = format!("{terms} points each, no cap");
    let cost = cost_line(penalty, &cause, WEIGHT_ERROR_HANDLING);
    finish(penalty, findings, cost)
}

pub(super) fn score_type_safety(ic: &IssueCounts, file_count: usize) -> DimensionScore {
    let mut findings = Vec::new();

    let dynamic_count = ic.get("avoid-dynamic");
    let type_assert = ic.get("avoid-unnecessary-type-assertions");
    let type_cast = ic.get("avoid-unnecessary-type-casts");

    if dynamic_count > 0 {
        findings.push(format!("{} uses of 'dynamic' type", dynamic_count));
    }
    if type_assert > 0 {
        findings.push(format!("{} unnecessary type assertions", type_assert));
    }
    if type_cast > 0 {
        findings.push(format!("{} unnecessary type casts", type_cast));
    }

    let dynamic_penalty =
        (ratio(dynamic_count, file_count) * DYNAMIC_POINTS).min(DYNAMIC_CAP) as u32;
    let assert_penalty = (type_assert + type_cast) as u32;
    let penalty = dynamic_penalty + assert_penalty;

    let mut parts = Vec::new();
    if dynamic_penalty > 0 {
        parts.push(format!(
            "{dynamic_count} 'dynamic' across {file_count} file(s), {DYNAMIC_POINTS} points per use per file, at most {DYNAMIC_CAP} (-{dynamic_penalty})"
        ));
    }
    if assert_penalty > 0 {
        parts.push(format!(
            "{assert_penalty} unnecessary type assertion(s)/cast(s) at 1 point each, no cap"
        ));
    }
    let cost = cost_line(penalty, &parts.join(" + "), WEIGHT_TYPE_SAFETY);
    finish(penalty, findings, cost)
}

pub(super) fn score_security(ic: &IssueCounts) -> DimensionScore {
    let mut findings = Vec::new();

    let creds = ic.get("avoid-hardcoded-credentials");
    let print_prod = ic.get("avoid-print-in-production");

    if creds > 0 {
        findings.push(format!("{} hardcoded credentials", creds));
    }
    if print_prod > 0 {
        findings.push(format!("{} print() calls in production code", print_prod));
    }

    let penalty = (creds * 25 + print_prod * 2) as u32;
    let terms = per_issue_terms(&[
        (creds, "hardcoded credential", 25),
        (print_prod, "print()", 2),
    ]);
    let cause = format!("{terms} points each, no cap");
    let cost = cost_line(penalty, &cause, WEIGHT_SECURITY);
    finish(penalty, findings, cost)
}

pub(super) fn score_convention(ic: &IssueCounts, file_count: usize) -> DimensionScore {
    let mut findings = Vec::new();

    let naming = ic.get("prefer-correct-identifier-length");
    let file_name = ic.get("prefer-match-file-name");
    let trailing_comma = ic.get("prefer-trailing-comma");
    let bool_params = ic.get("prefer-named-boolean-parameters");

    if naming > 0 {
        findings.push(format!("{} identifier length issues", naming));
    }
    if file_name > 0 {
        findings.push(format!("{} file naming mismatches", file_name));
    }
    if bool_params > 0 {
        findings.push(format!("{} positional boolean parameters", bool_params));
    }

    let scored = naming + file_name + bool_params;
    let penalty = (ratio(scored, file_count) * 20.0).min(50.0) as u32;
    let cause = format!(
        "{scored} naming issue(s) across {file_count} file(s), 20 points per issue per file, at most 50"
    );
    findings.extend(cost_line(penalty, &cause, WEIGHT_CONVENTION));
    // Formatting is dart format's job, so it is reported but not scored.
    if trailing_comma > 0 {
        findings.push(format!(
            "{trailing_comma} missing trailing commas (formatting; not scored)"
        ));
    }
    finish(penalty, findings, None)
}

pub(super) fn score_complexity(ic: &IssueCounts, file_count: usize) -> DimensionScore {
    let mut findings = Vec::new();

    let long_fn = ic.get("avoid-long-functions");
    let nested = ic.get("avoid-nested-conditionals");
    let long_params = ic.get("avoid-long-parameter-list");
    let widget_nesting = ic.get("avoid-excessive-widget-nesting");

    if long_fn > 0 {
        findings.push(format!("{} overly long functions", long_fn));
    }
    if nested > 0 {
        findings.push(format!("{} deeply nested conditionals", nested));
    }
    if long_params > 0 {
        findings.push(format!(
            "{} functions with too many parameters",
            long_params
        ));
    }
    if widget_nesting > 0 {
        findings.push(format!(
            "{} excessively nested widget trees",
            widget_nesting
        ));
    }

    // Long functions are scored lightly: most are Flutter build methods, whose
    // depth is already scored by avoid-excessive-widget-nesting.
    let structural = nested + long_params + widget_nesting;
    let long_fn_points = ratio(long_fn, file_count) * LONG_FUNCTION_POINTS;
    let structural_points = ratio(structural, file_count) * STRUCTURAL_POINTS;
    let penalty = (long_fn_points + structural_points).min(COMPLEXITY_CAP) as u32;
    let mut terms = Vec::new();
    if long_fn > 0 {
        terms.push(format!(
            "{long_fn} long function(s) at {LONG_FUNCTION_POINTS}"
        ));
    }
    if structural > 0 {
        terms.push(format!(
            "{structural} nesting/parameter issue(s) at {STRUCTURAL_POINTS}"
        ));
    }
    let cause = format!(
        "{} points per issue per file across {file_count} file(s), at most {COMPLEXITY_CAP}",
        terms.join(" + ")
    );
    let cost = cost_line(penalty, &cause, WEIGHT_COMPLEXITY);
    finish(penalty, findings, cost)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(pairs: &[(&str, usize)]) -> IssueCounts {
        IssueCounts {
            counts: pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        }
    }

    /// The findings of `dim` that are cost lines.
    fn cost_lines(dim: &DimensionScore) -> Vec<&String> {
        dim.findings.iter().filter(|f| f.starts_with('-')).collect()
    }

    #[test]
    fn convention_findings_say_what_was_scored() {
        let only_commas = score_convention(&counts(&[("prefer-trailing-comma", 8)]), 1);
        assert_eq!(only_commas.score, 100);
        assert!(only_commas
            .findings
            .iter()
            .any(|f| f.contains("not scored")));
        let bools = score_convention(&counts(&[("prefer-named-boolean-parameters", 2)]), 4);
        assert_eq!(bools.score, 90);
        assert!(bools
            .findings
            .iter()
            .any(|f| f.contains("positional boolean")));
        assert!(bools.findings.iter().any(|f| f.starts_with("-10:")));
    }

    #[test]
    fn throw_in_catch_findings_lower_error_handling() {
        let clean = score_error_handling(&counts(&[]));
        let dirty = score_error_handling(&counts(&[("avoid-throw-in-catch-block", 2)]));
        assert!(
            dirty.score < clean.score,
            "{} vs {}",
            dirty.score,
            clean.score
        );
    }

    #[test]
    fn error_handling_cost_line_states_penalty_rule_and_overall_effect() {
        let dim = score_error_handling(&counts(&[
            ("avoid-empty-catch", 3),
            ("avoid-unawaited-futures", 7),
        ]));
        assert_eq!(dim.score, 55);
        assert_eq!(
            dim.findings,
            vec![
                "3 empty catch blocks",
                "7 unawaited futures",
                "-45: 3 empty catch at 8 + 7 unawaited future at 3 points each, no cap; \
                 about -11 overall at 25% weight",
            ]
        );
    }

    #[test]
    fn type_safety_cost_line_splits_dynamic_ratio_from_casts() {
        let dim = score_type_safety(
            &counts(&[("avoid-dynamic", 61), ("avoid-unnecessary-type-casts", 2)]),
            50,
        );
        assert_eq!(dim.score, 80);
        assert_eq!(
            cost_lines(&dim),
            vec![
                "-20: 61 'dynamic' across 50 file(s), 15 points per use per file, at most 30 (-18) \
                 + 2 unnecessary type assertion(s)/cast(s) at 1 point each, no cap; \
                 about -3 overall at 15% weight"
            ]
        );
    }

    #[test]
    fn dynamic_alone_takes_at_most_30() {
        let dim = score_type_safety(&counts(&[("avoid-dynamic", 500)]), 10);
        assert_eq!(dim.score, 70);
    }

    #[test]
    fn long_functions_cost_less_than_structural_complexity() {
        let dim = score_complexity(&counts(&[("avoid-long-functions", 67)]), 20);
        assert_eq!(dim.score, 74);
        assert_eq!(
            cost_lines(&dim),
            vec![
                "-26: 67 long function(s) at 8 points per issue per file across 20 file(s), \
                 at most 40; about -4 overall at 15% weight"
            ]
        );
        let nested = score_complexity(&counts(&[("avoid-nested-conditionals", 10)]), 20);
        assert_eq!(nested.score, 88);
    }

    #[test]
    fn complexity_cost_line_names_the_cap() {
        let dim = score_complexity(
            &counts(&[
                ("avoid-long-functions", 67),
                ("avoid-excessive-widget-nesting", 30),
            ]),
            20,
        );
        assert_eq!(dim.score, 60);
        assert_eq!(
            cost_lines(&dim),
            vec![
                "-40: 67 long function(s) at 8 + 30 nesting/parameter issue(s) at 25 points \
                 per issue per file across 20 file(s), at most 40; about -6 overall at 15% weight"
            ]
        );
    }

    #[test]
    fn resource_and_security_cost_lines() {
        let resource = score_resource_safety(&counts(&[("ensure-dispose-lifecycle", 3)]));
        assert_eq!(
            cost_lines(&resource),
            vec!["-15: 3 undisposed at 5 points each, no cap; about -3 overall at 20% weight"]
        );
        let security = score_security(&counts(&[
            ("avoid-hardcoded-credentials", 1),
            ("avoid-print-in-production", 1),
        ]));
        assert_eq!(
            cost_lines(&security),
            vec![
                "-27: 1 hardcoded credential at 25 + 1 print() at 2 points each, no cap; \
                 about -4 overall at 15% weight"
            ]
        );
    }

    #[test]
    fn penalty_past_100_is_shown_as_the_floor() {
        let dim = score_error_handling(&counts(&[("avoid-empty-catch", 20)]));
        assert_eq!(dim.score, 0);
        assert_eq!(
            cost_lines(&dim),
            vec![
                "-100: 20 empty catch at 8 points each, no cap (160 before the dimension floors at 0); \
                 about -25 overall at 25% weight"
            ]
        );
    }

    #[test]
    fn small_penalty_says_under_one_point_overall() {
        let dim = score_security(&counts(&[("avoid-print-in-production", 1)]));
        assert_eq!(
            cost_lines(&dim),
            vec!["-2: 1 print() at 2 points each, no cap; under 1 point overall at 15% weight"]
        );
    }

    #[test]
    fn zero_penalty_adds_no_cost_line() {
        // Clean dimensions.
        let ic = counts(&[]);
        for dim in [
            score_resource_safety(&ic),
            score_error_handling(&ic),
            score_type_safety(&ic, 10),
            score_security(&ic),
            score_convention(&ic, 10),
            score_complexity(&ic, 10),
        ] {
            assert!(dim.findings.is_empty(), "{:?}", dim.findings);
        }
        // Findings whose per-file ratio rounds down to no penalty.
        let ic = counts(&[
            ("avoid-dynamic", 1),
            ("avoid-long-functions", 1),
            ("prefer-correct-identifier-length", 1),
        ]);
        for dim in [
            score_type_safety(&ic, 100),
            score_complexity(&ic, 100),
            score_convention(&ic, 100),
        ] {
            assert_eq!(dim.score, 100);
            assert!(cost_lines(&dim).is_empty(), "{:?}", dim.findings);
            assert_eq!(dim.findings.len(), 1, "{:?}", dim.findings);
        }
    }
}
