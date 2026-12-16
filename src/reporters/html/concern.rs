//! "Level of concern" breakdown grouping issues by concern area.

use super::*;

pub(super) struct ConcernArea {
    pub(super) name: &'static str,
    pub(super) icon: &'static str,
    pub(super) description: &'static str,
    pub(super) count: usize,
    pub(super) error_count: usize,
}

pub(super) fn classify_concern(rule: &str) -> &'static str {
    match rule {
        r if r.contains("credential") || r.contains("security") || r.contains("hardcoded") => {
            "Security"
        }
        r if r.contains("catch")
            || r.contains("async-void")
            || r.contains("unawaited")
            || r.contains("specific-catch") =>
        {
            "Error Handling"
        }
        r if r.contains("dynamic") || r.contains("type") || r.contains("equatable") => {
            "Type Safety"
        }
        r if r.contains("long-function")
            || r.contains("long-parameter")
            || r.contains("complexity")
            || r.contains("nesting") =>
        {
            "Complexity"
        }
        r if r.contains("widget")
            || r.contains("rebuild")
            || r.contains("build-method")
            || r.contains("const-constructor")
            || r.contains("await-in-loop") =>
        {
            "Performance"
        }
        r if r.contains("dispose") || r.contains("unused") || r.contains("dead-code") => {
            "Resource Safety"
        }
        r if r.contains("late") || r.contains("avoid-") => "Code Smells",
        _ => "Conventions",
    }
}

pub(super) fn concern_level_label(score: f64) -> (&'static str, &'static str) {
    match score as u32 {
        0..=2 => ("Low", "#10b981"),
        3..=8 => ("Moderate", "#6366f1"),
        9..=20 => ("Elevated", "#f59e0b"),
        21..=50 => ("High", "#f97316"),
        _ => ("Critical", "#ef4444"),
    }
}

pub(super) fn level_of_concern_section(issues: &[Issue], file_count: usize) -> String {
    let mut areas: HashMap<&str, (usize, usize)> = HashMap::new();
    for issue in issues {
        let area = classify_concern(&issue.rule);
        let entry = areas.entry(area).or_insert((0, 0));
        entry.0 += 1;
        if issue.severity == Severity::Error {
            entry.1 += 1;
        }
    }

    let fc = if file_count == 0 { 1 } else { file_count };

    let concern_defs: Vec<(&str, &str, &str)> = vec![
        (
            "Security",
            "&#128274;",
            "Hardcoded credentials, sensitive data exposure",
        ),
        (
            "Error Handling",
            "&#9888;",
            "Empty catches, unhandled futures, async void",
        ),
        (
            "Type Safety",
            "&#128295;",
            "Dynamic types, missing type annotations",
        ),
        (
            "Complexity",
            "&#129518;",
            "Long functions, deep nesting, high cyclomatic complexity",
        ),
        (
            "Performance",
            "&#9889;",
            "Widget rebuilds, missing const, unawaited futures",
        ),
        (
            "Resource Safety",
            "&#128451;",
            "Missing dispose, unused code, dead code",
        ),
        (
            "Code Smells",
            "&#128065;",
            "Late keywords, avoidable patterns",
        ),
        (
            "Conventions",
            "&#128221;",
            "Naming, formatting, trailing commas",
        ),
    ];

    let mut concern_areas: Vec<ConcernArea> = concern_defs
        .iter()
        .map(|(name, icon, desc)| {
            let (count, error_count) = areas.get(name).copied().unwrap_or((0, 0));
            ConcernArea {
                name,
                icon,
                description: desc,
                count,
                error_count,
            }
        })
        .collect();

    concern_areas.sort_by(|a, b| {
        let a_score = a.error_count * 10 + a.count;
        let b_score = b.error_count * 10 + b.count;
        b_score.cmp(&a_score)
    });

    let max_count = concern_areas
        .iter()
        .map(|a| a.count)
        .max()
        .unwrap_or(1)
        .max(1);

    let mut html = String::from(
        r#"<div class="section-card concern-section">
  <h3>Level of Concern</h3>
  <p class="section-sub">Issue distribution across concern areas &mdash; higher bars indicate areas needing attention</p>
  <div class="concern-grid">"#,
    );

    for area in &concern_areas {
        let per_file = area.count as f64 / fc as f64;
        let score = area.error_count as f64 * 3.0 + per_file * 5.0;
        let (level, color) = concern_level_label(score);
        let bar_pct = (area.count as f64 / max_count as f64 * 100.0) as u32;

        html.push_str(&format!(
            r##"<div class="concern-card">
  <div class="concern-header">
    <span class="concern-icon">{icon}</span>
    <div class="concern-title">
      <span class="concern-name">{name}</span>
      <span class="concern-desc">{desc}</span>
    </div>
    <div class="concern-badge-wrap">
      <span class="concern-level" style="color:{color};border-color:{color}">{level}</span>
    </div>
  </div>
  <div class="concern-bar-wrap">
    <div class="concern-bar-track">
      <div class="concern-bar-fill" style="width:{pct}%;background:{color}"></div>
    </div>
    <div class="concern-stats">
      <span class="concern-count">{count} issue{s}</span>{err_badge}
    </div>
  </div>
</div>"##,
            icon = area.icon,
            name = area.name,
            desc = area.description,
            color = color,
            level = level,
            pct = bar_pct,
            count = area.count,
            s = if area.count != 1 { "s" } else { "" },
            err_badge = if area.error_count > 0 {
                format!(
                    r#"<span class="concern-err">{} error{}</span>"#,
                    area.error_count,
                    if area.error_count != 1 { "s" } else { "" }
                )
            } else {
                String::new()
            }
        ));
    }

    html.push_str("</div></div>");
    html
}
