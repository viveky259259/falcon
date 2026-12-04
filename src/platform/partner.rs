//! Integrations that ship with Falcon: MCP setups for AI coding tools, the
//! VS Code extension, and CI templates. Every entry links to files in this
//! repository. Falcon has no partner or certification program.

use colored::Colorize;
use serde::{Deserialize, Serialize};

/// A registered partner integration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partner {
    pub name: String,
    pub category: PartnerCategory,
    pub integration_type: IntegrationType,
    pub description: String,
    pub status: PartnerStatus,
    pub docs_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PartnerCategory {
    AiTool,
    Ide,
    CiCd,
    CloudPlatform,
    QualityTool,
}

impl std::fmt::Display for PartnerCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AiTool => write!(f, "AI Tool"),
            Self::Ide => write!(f, "IDE"),
            Self::CiCd => write!(f, "CI/CD"),
            Self::CloudPlatform => write!(f, "Cloud Platform"),
            Self::QualityTool => write!(f, "Quality Tool"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IntegrationType {
    Mcp,
    Sdk,
    Api,
    Cli,
    Plugin,
}

impl std::fmt::Display for IntegrationType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mcp => write!(f, "MCP"),
            Self::Sdk => write!(f, "SDK"),
            Self::Api => write!(f, "API"),
            Self::Cli => write!(f, "CLI"),
            Self::Plugin => write!(f, "Plugin"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PartnerStatus {
    /// Ships in this repository and works today.
    Available,
    InProgress,
    Planned,
}

impl std::fmt::Display for PartnerStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Available => write!(f, "Available"),
            Self::InProgress => write!(f, "In Progress"),
            Self::Planned => write!(f, "Planned"),
        }
    }
}

const REPO_BLOB: &str = "https://github.com/viveky259259/falcon/blob/master";

fn available(
    name: &str,
    category: PartnerCategory,
    integration_type: IntegrationType,
    description: &str,
    path: &str,
) -> Partner {
    Partner {
        name: name.to_string(),
        category,
        integration_type,
        description: description.to_string(),
        status: PartnerStatus::Available,
        docs_url: format!("{REPO_BLOB}/{path}"),
    }
}

/// List the integrations that ship in this repository.
pub fn list_partners() -> Vec<Partner> {
    use IntegrationType::{Cli, Mcp, Plugin};
    use PartnerCategory::{AiTool, CiCd, Ide, QualityTool};
    vec![
        available("Claude Code", AiTool, Mcp, "Run falcon-mcp as an MCP server so Claude Code can lint, review and explain Flutter code", "docs/install/claude-code.md"),
        available("Cursor", AiTool, Mcp, "Run falcon-mcp as an MCP server inside Cursor", "docs/install/cursor.md"),
        available("Cline", AiTool, Mcp, "Run falcon-mcp as an MCP server inside Cline", "docs/install/cline.md"),
        available("VS Code", Ide, Plugin, "Extension built on falcon-lsp: diagnostics and quick fixes; install from a VSIX build", "docs/vsix-install.md"),
        available("GitHub Actions", CiCd, Cli, "Composite action with fail-on gating, baselines and SARIF upload to code scanning", "action/README.md"),
        available("GitLab CI", CiCd, Cli, "Pipeline template that publishes a GitLab code quality report", "ci-templates/gitlab-ci.yml"),
        available("Bitbucket Pipelines", CiCd, Cli, "Pipeline template that runs Falcon on every push", "ci-templates/bitbucket-pipelines.yml"),
        available("SonarQube", QualityTool, Cli, "Import findings written with `--format sonar`", "docs/cli-reference.md"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- PartnerCategory::Display ---

    #[test]
    fn partner_category_display_ai_tool() {
        assert_eq!(PartnerCategory::AiTool.to_string(), "AI Tool");
    }

    #[test]
    fn partner_category_display_ide() {
        assert_eq!(PartnerCategory::Ide.to_string(), "IDE");
    }

    #[test]
    fn partner_category_display_cicd() {
        assert_eq!(PartnerCategory::CiCd.to_string(), "CI/CD");
    }

    #[test]
    fn partner_category_display_cloud_platform() {
        assert_eq!(PartnerCategory::CloudPlatform.to_string(), "Cloud Platform");
    }

    #[test]
    fn partner_category_display_quality_tool() {
        assert_eq!(PartnerCategory::QualityTool.to_string(), "Quality Tool");
    }

    // --- IntegrationType::Display ---

    #[test]
    fn integration_type_display_mcp() {
        assert_eq!(IntegrationType::Mcp.to_string(), "MCP");
    }

    #[test]
    fn integration_type_display_sdk() {
        assert_eq!(IntegrationType::Sdk.to_string(), "SDK");
    }

    #[test]
    fn integration_type_display_api() {
        assert_eq!(IntegrationType::Api.to_string(), "API");
    }

    #[test]
    fn integration_type_display_cli() {
        assert_eq!(IntegrationType::Cli.to_string(), "CLI");
    }

    #[test]
    fn integration_type_display_plugin() {
        assert_eq!(IntegrationType::Plugin.to_string(), "Plugin");
    }

    // --- PartnerStatus::Display ---

    #[test]
    fn partner_status_display_available() {
        assert_eq!(PartnerStatus::Available.to_string(), "Available");
    }

    #[test]
    fn partner_status_display_in_progress() {
        assert_eq!(PartnerStatus::InProgress.to_string(), "In Progress");
    }

    #[test]
    fn partner_status_display_planned() {
        assert_eq!(PartnerStatus::Planned.to_string(), "Planned");
    }

    // --- list_partners ---

    #[test]
    fn list_partners_returns_eight_entries() {
        let partners = list_partners();
        assert_eq!(partners.len(), 8);
    }

    #[test]
    fn list_partners_first_is_claude_code_over_mcp() {
        let p = &list_partners()[0];
        assert_eq!(p.name, "Claude Code");
        assert_eq!(p.category.to_string(), "AI Tool");
        assert_eq!(p.integration_type.to_string(), "MCP");
    }

    #[test]
    fn every_listed_integration_is_available_today() {
        for p in list_partners() {
            assert_eq!(p.status, PartnerStatus::Available, "{}", p.name);
        }
    }

    #[test]
    fn every_docs_url_points_at_a_file_in_this_repo() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for p in list_partners() {
            let rel = p
                .docs_url
                .strip_prefix(&format!("{REPO_BLOB}/"))
                .unwrap_or_else(|| panic!("{} links outside the repo: {}", p.name, p.docs_url));
            assert!(
                root.join(rel).is_file(),
                "{} links to missing {}",
                p.name,
                rel
            );
        }
    }

    #[test]
    fn list_partners_docs_urls_non_empty() {
        for p in list_partners() {
            assert!(!p.docs_url.is_empty(), "docs_url empty for {}", p.name);
            assert!(
                p.docs_url.starts_with("https://"),
                "docs_url not https for {}",
                p.name
            );
        }
    }

    #[test]
    fn list_partners_descriptions_non_empty() {
        for p in list_partners() {
            assert!(
                !p.description.is_empty(),
                "description empty for {}",
                p.name
            );
        }
    }

    // --- Partner clone ---

    #[test]
    fn partner_clone_is_equal() {
        let original = list_partners().remove(0);
        let cloned = original.clone();
        assert_eq!(original.name, cloned.name);
        assert_eq!(original.docs_url, cloned.docs_url);
        assert_eq!(original.status, cloned.status);
    }

    // --- Partner serde round-trip ---

    #[test]
    fn partner_serde_round_trip() {
        let partners = list_partners();
        let json = serde_json::to_string(&partners).expect("serialize failed");
        let decoded: Vec<Partner> = serde_json::from_str(&json).expect("deserialize failed");
        assert_eq!(decoded.len(), partners.len());
        assert_eq!(decoded[0].name, partners[0].name);
        assert_eq!(decoded[0].status, partners[0].status);
    }

    #[test]
    fn partner_category_serde_round_trip() {
        let variants = vec![
            PartnerCategory::AiTool,
            PartnerCategory::Ide,
            PartnerCategory::CiCd,
            PartnerCategory::CloudPlatform,
            PartnerCategory::QualityTool,
        ];
        for v in variants {
            let json = serde_json::to_string(&v).unwrap();
            let decoded: PartnerCategory = serde_json::from_str(&json).unwrap();
            assert_eq!(v.to_string(), decoded.to_string());
        }
    }

    #[test]
    fn partner_status_serde_round_trip() {
        let variants = vec![
            PartnerStatus::Available,
            PartnerStatus::InProgress,
            PartnerStatus::Planned,
        ];
        for v in variants {
            let json = serde_json::to_string(&v).unwrap();
            let decoded: PartnerStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, decoded);
        }
    }

    #[test]
    fn integration_type_serde_round_trip() {
        let variants = vec![
            IntegrationType::Mcp,
            IntegrationType::Sdk,
            IntegrationType::Api,
            IntegrationType::Cli,
            IntegrationType::Plugin,
        ];
        for v in variants {
            let json = serde_json::to_string(&v).unwrap();
            let decoded: IntegrationType = serde_json::from_str(&json).unwrap();
            assert_eq!(v.to_string(), decoded.to_string());
        }
    }
}

/// Print partner registry.
pub fn print_partners(partners: &[Partner]) {
    println!();
    println!("  {} Integrations", "falcon".bright_cyan().bold());
    println!();

    let available: Vec<&Partner> = partners
        .iter()
        .filter(|p| p.status == PartnerStatus::Available)
        .collect();
    let in_progress: Vec<&Partner> = partners
        .iter()
        .filter(|p| p.status == PartnerStatus::InProgress)
        .collect();
    let planned: Vec<&Partner> = partners
        .iter()
        .filter(|p| p.status == PartnerStatus::Planned)
        .collect();

    if !available.is_empty() {
        println!("  {} Available:", "✓".green().bold());
        for p in &available {
            println!(
                "    {} {:<25} [{}] via {}",
                "●".green(),
                p.name.bright_white().bold(),
                p.category.to_string().bright_cyan(),
                p.integration_type
            );
            println!("      {}", p.description.dimmed());
            println!("      {}", p.docs_url.dimmed());
        }
        println!();
    }

    if !in_progress.is_empty() {
        println!("  {} In Progress:", "▸".yellow());
        for p in &in_progress {
            println!(
                "    {} {:<25} [{}] via {}",
                "●".yellow(),
                p.name.bright_white(),
                p.category.to_string().bright_cyan(),
                p.integration_type
            );
        }
        println!();
    }

    if !planned.is_empty() {
        println!("  {} Planned:", "○".dimmed());
        for p in &planned {
            println!("    {} {:<25} [{}]", "○".dimmed(), p.name, p.category);
        }
        println!();
    }
}
