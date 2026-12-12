//! The six per-dimension scorers that feed the overall AI Code Quality Score.

use super::*;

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

    let penalty = (dispose_count + stream_count) * 5;
    let score = 100u32.saturating_sub(penalty as u32);
    DimensionScore::new(score, findings)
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

    let penalty = empty_catch * 8 + unawaited * 3 + generic_catch * 2 + throw_in_catch * 4;
    let score = 100u32.saturating_sub(penalty as u32);
    DimensionScore::new(score, findings)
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

    let per_file = if file_count > 0 {
        dynamic_count as f64 / file_count as f64
    } else {
        0.0
    };
    let penalty = (per_file * 30.0).min(60.0) as u32 + (type_assert + type_cast) as u32;
    let score = 100u32.saturating_sub(penalty);
    DimensionScore::new(score, findings)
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

    let penalty = creds * 25 + print_prod * 2;
    let score = 100u32.saturating_sub(penalty as u32);
    DimensionScore::new(score, findings)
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
    let per_file = if file_count > 0 {
        scored as f64 / file_count as f64
    } else {
        0.0
    };
    let penalty = (per_file * 20.0).min(50.0) as u32;
    let score = 100u32.saturating_sub(penalty);
    if scored > 0 {
        findings.push(format!(
            "-{penalty}: {scored} naming issue(s) across {file_count} file(s), 20 points per issue per file, at most 50"
        ));
    }
    // Formatting is dart format's job, so it is reported but not scored.
    if trailing_comma > 0 {
        findings.push(format!(
            "{trailing_comma} missing trailing commas (formatting; not scored)"
        ));
    }
    DimensionScore::new(score, findings)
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

    let per_file = if file_count > 0 {
        (long_fn + nested + long_params + widget_nesting) as f64 / file_count as f64
    } else {
        0.0
    };
    let penalty = (per_file * 25.0).min(60.0) as u32;
    let score = 100u32.saturating_sub(penalty);
    DimensionScore::new(score, findings)
}
