use colored::Colorize;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

// A sibling file, kept a child module so it can use the private score types.
#[path = "dimensions.rs"]
mod dimensions;
use dimensions::{
    score_complexity, score_convention, score_error_handling, score_resource_safety,
    score_security, score_type_safety,
};

// How much each dimension counts towards the overall score.
const WEIGHT_RESOURCE_SAFETY: f64 = 0.20;
const WEIGHT_ERROR_HANDLING: f64 = 0.25;
const WEIGHT_TYPE_SAFETY: f64 = 0.15;
const WEIGHT_SECURITY: f64 = 0.15;
const WEIGHT_CONVENTION: f64 = 0.10;
const WEIGHT_COMPLEXITY: f64 = 0.15;

/// Letter grade for an AI code quality score.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Grade {
    A,
    B,
    C,
    D,
    F,
}

impl std::fmt::Display for Grade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Grade::A => write!(f, "A"),
            Grade::B => write!(f, "B"),
            Grade::C => write!(f, "C"),
            Grade::D => write!(f, "D"),
            Grade::F => write!(f, "F"),
        }
    }
}

/// AI Code Quality Score with 6-dimension breakdown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiCodeScore {
    pub overall: u32,
    pub resource_safety: DimensionScore,
    pub error_handling: DimensionScore,
    pub type_safety: DimensionScore,
    pub security: DimensionScore,
    pub convention_match: DimensionScore,
    pub complexity: DimensionScore,
    pub file_count: usize,
    pub total_issues: usize,
    pub grade: Grade,
    /// `avoid-hardcoded-credentials` findings. Any one of them blocks "Production Ready".
    #[serde(default)]
    pub hardcoded_credentials: usize,
}

/// Release label printed with the score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Readiness {
    ProductionReady,
    NearProductionReady,
    NeedsImprovement,
}

impl AiCodeScore {
    /// The release label. A hardcoded credential caps it at `NeedsImprovement` whatever
    /// the number: it costs only about 4 overall points, so a project leaking a key could
    /// otherwise score 85+ and be labelled production ready.
    pub fn readiness(&self) -> Readiness {
        if self.hardcoded_credentials > 0 {
            Readiness::NeedsImprovement
        } else if self.overall >= 85 {
            Readiness::ProductionReady
        } else if self.overall >= 70 {
            Readiness::NearProductionReady
        } else {
            Readiness::NeedsImprovement
        }
    }
}

/// Score for a single dimension with detected findings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DimensionScore {
    pub score: u32,
    pub findings: Vec<String>,
}

impl DimensionScore {
    fn new(score: u32, findings: Vec<String>) -> Self {
        Self {
            score: score.min(100),
            findings,
        }
    }
}

/// Pre-computed issue counts by rule name, built in a single pass.
struct IssueCounts {
    counts: HashMap<String, usize>,
}

impl IssueCounts {
    fn from_issues(issues: &[crate::reporters::Issue]) -> Self {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for issue in issues {
            *counts.entry(issue.rule.clone()).or_default() += 1;
        }
        Self { counts }
    }

    fn get(&self, rule: &str) -> usize {
        self.counts.get(rule).copied().unwrap_or(0)
    }
}

/// Calculate AI Code Quality Score for a project at `root`.
/// Returns an error if the path doesn't exist or config is invalid.
pub fn calculate_ai_score(root: &Path) -> anyhow::Result<AiCodeScore> {
    if !root.exists() {
        anyhow::bail!("Path does not exist: {}", root.display());
    }

    // For a single Dart file, `load` uses the nearest falcon.yaml above it.
    let config = crate::config::FalconConfig::load(root)?;
    let falcon = crate::Falcon::new(config)?;
    let report = falcon.analyze(root)?;

    score_from_report(&report)
}

/// Calculate AI Code Quality Score from a pre-existing analysis report.
/// Avoids duplicate analysis when the caller already has results.
pub fn score_from_report(report: &crate::reporters::AnalysisReport) -> anyhow::Result<AiCodeScore> {
    let issues = &report.issues;
    let file_count = report.file_count;
    let ic = IssueCounts::from_issues(issues);

    let resource_safety = score_resource_safety(&ic);
    let error_handling = score_error_handling(&ic);
    let type_safety = score_type_safety(&ic, file_count);
    let security = score_security(&ic);
    let convention_match = score_convention(&ic, file_count);
    let complexity = score_complexity(&ic, file_count);

    let overall = (resource_safety.score as f64 * WEIGHT_RESOURCE_SAFETY
        + error_handling.score as f64 * WEIGHT_ERROR_HANDLING
        + type_safety.score as f64 * WEIGHT_TYPE_SAFETY
        + security.score as f64 * WEIGHT_SECURITY
        + convention_match.score as f64 * WEIGHT_CONVENTION
        + complexity.score as f64 * WEIGHT_COMPLEXITY) as u32;

    let grade = match overall {
        90..=100 => Grade::A,
        80..=89 => Grade::B,
        70..=79 => Grade::C,
        60..=69 => Grade::D,
        _ => Grade::F,
    };

    Ok(AiCodeScore {
        overall,
        resource_safety,
        error_handling,
        type_safety,
        security,
        convention_match,
        complexity,
        file_count,
        total_issues: issues.len(),
        grade,
        hardcoded_credentials: ic.get("avoid-hardcoded-credentials"),
    })
}

/// Print an AI Code Quality Score to the console.
pub fn print_ai_score(score: &AiCodeScore) {
    println!();
    println!("  {} AI Code Quality Score", "falcon".bright_cyan().bold());
    println!();

    let grade_color = match score.grade {
        Grade::A => score.overall.to_string().bright_green().bold(),
        Grade::B => score.overall.to_string().green().bold(),
        Grade::C => score.overall.to_string().yellow().bold(),
        Grade::D => score.overall.to_string().red(),
        Grade::F => score.overall.to_string().bright_red().bold(),
    };

    println!(
        "  AI Code Quality Score: {}/100 (Grade: {})",
        grade_color,
        match score.grade {
            Grade::A => "A".bright_green().bold(),
            Grade::B => "B".green().bold(),
            Grade::C => "C".yellow().bold(),
            Grade::D => "D".red(),
            Grade::F => "F".bright_red().bold(),
        }
    );
    println!();

    print_dimension(
        "Resource Safety",
        &score.resource_safety,
        WEIGHT_RESOURCE_SAFETY,
    );
    print_dimension(
        "Error Handling",
        &score.error_handling,
        WEIGHT_ERROR_HANDLING,
    );
    print_dimension("Type Safety", &score.type_safety, WEIGHT_TYPE_SAFETY);
    print_dimension("Security", &score.security, WEIGHT_SECURITY);
    print_dimension(
        "Convention Match",
        &score.convention_match,
        WEIGHT_CONVENTION,
    );
    print_dimension("Complexity", &score.complexity, WEIGHT_COMPLEXITY);

    println!();
    println!(
        "  {} files analyzed, {} total issues",
        score.file_count, score.total_issues
    );

    println!();
    match score.readiness() {
        Readiness::ProductionReady => println!(
            "  {} Production Ready — qualifies for Falcon Certified badge",
            "✓".green().bold()
        ),
        Readiness::NeedsImprovement if score.hardcoded_credentials > 0 => println!(
            "  {} Needs Improvement — remove {} hardcoded credential{} before release, whatever the score",
            "⚠".red(),
            score.hardcoded_credentials,
            if score.hardcoded_credentials == 1 { "" } else { "s" }
        ),
        Readiness::NearProductionReady => println!(
            "  {} Near Production Ready — address findings above to reach 85+",
            "▸".yellow()
        ),
        Readiness::NeedsImprovement => println!(
            "  {} Needs Improvement — focus on error handling and resource safety first",
            "⚠".red()
        ),
    }
    println!();
}

fn print_dimension(name: &str, dim: &DimensionScore, weight: f64) {
    let bar_len = (dim.score as f64 / 5.0) as usize;
    let bar_full = "█".repeat(bar_len);
    let bar_empty = "░".repeat(20 - bar_len);

    let score_color = if dim.score >= 80 {
        format!("{:>3}/100", dim.score).green()
    } else if dim.score >= 60 {
        format!("{:>3}/100", dim.score).yellow()
    } else {
        format!("{:>3}/100", dim.score).red()
    };

    println!(
        "    {:<20} {} {}{} ({:.0}% weight)",
        name,
        score_color,
        bar_full.bright_cyan(),
        bar_empty.dimmed(),
        weight * 100.0
    );

    for finding in &dim.findings {
        println!(
            "                         {} {}",
            "·".dimmed(),
            finding.dimmed()
        );
    }
}

/// Generate a shields.io badge markdown string for README embedding.
pub fn generate_badge(score: &AiCodeScore) -> String {
    let color = match score.overall {
        90..=100 => "brightgreen",
        80..=89 => "green",
        70..=79 => "yellow",
        60..=69 => "orange",
        _ => "red",
    };
    format!(
        "![Falcon AI Score](https://img.shields.io/badge/Falcon_AI_Score-{}/100-{})",
        score.overall, color
    )
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn every_rule_the_score_reads_is_registered() {
        let known = crate::rules::all_rule_names();
        let source = [include_str!("score.rs"), include_str!("dimensions.rs")].concat();
        let mut checked = 0;
        for chunk in source.split("ic.get(\"").skip(1) {
            let name = chunk.split('"').next().unwrap();
            assert!(
                known.iter().any(|k| k == name),
                "score reads unknown rule `{name}`, so it can never count findings"
            );
            checked += 1;
        }
        assert!(checked >= 10, "expected to find the score's rule lookups");
    }

    fn report_with(rules: &[&str]) -> crate::reporters::AnalysisReport {
        crate::reporters::AnalysisReport {
            issues: rules
                .iter()
                .map(|rule| crate::reporters::Issue {
                    rule: rule.to_string(),
                    message: String::new(),
                    severity: crate::config::Severity::Error,
                    file: std::path::PathBuf::from("lib/a.dart"),
                    line: 1,
                    column: 1,
                })
                .collect(),
            metrics: Vec::new(),
            file_count: 1,
            project_path: None,
        }
    }

    #[test]
    fn hardcoded_credential_caps_readiness() {
        // The site's example: one leaked key, three undisposed controllers, an empty catch.
        let mut rules = vec!["avoid-hardcoded-credentials", "avoid-empty-catch"];
        rules.extend(["ensure-dispose-lifecycle"; 3]);
        let mut report = report_with(&rules);
        report.file_count = 5;
        let score = score_from_report(&report).unwrap();
        assert!(
            score.overall >= 85,
            "fixture should score 85+, got {}",
            score.overall
        );
        assert_eq!(score.hardcoded_credentials, 1);
        assert_eq!(score.readiness(), Readiness::NeedsImprovement);
    }

    #[test]
    fn readiness_follows_score_without_credentials() {
        let clean = score_from_report(&report_with(&[])).unwrap();
        assert_eq!(clean.readiness(), Readiness::ProductionReady);
        let mut middling = clean.clone();
        middling.overall = 75;
        assert_eq!(middling.readiness(), Readiness::NearProductionReady);
        middling.overall = 60;
        assert_eq!(middling.readiness(), Readiness::NeedsImprovement);
    }

    #[test]
    fn stored_scores_without_credential_count_still_load() {
        let mut json = serde_json::to_value(score_from_report(&report_with(&[])).unwrap()).unwrap();
        json.as_object_mut()
            .unwrap()
            .remove("hardcoded_credentials");
        let score: AiCodeScore = serde_json::from_value(json).unwrap();
        assert_eq!(score.hardcoded_credentials, 0);
    }
}
