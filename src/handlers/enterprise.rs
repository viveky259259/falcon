//! Manage, cloud, enterprise and community handlers.

use super::*;

/// Every `manage` analysis reads a project directory; reject anything else up
/// front instead of reporting on an empty project or a config parse error.
pub(crate) fn ensure_project_dir(path: &Path) -> Result<()> {
    if !path.is_dir() {
        anyhow::bail!("{} is not an existing project directory", path.display());
    }
    Ok(())
}

pub(crate) fn handle_manage(action: ManageAction) -> Result<()> {
    let path = match &action {
        ManageAction::Health { path, .. }
        | ManageAction::Deps { path }
        | ManageAction::Arch { path, .. }
        | ManageAction::Maint { path }
        | ManageAction::Build { path }
        | ManageAction::All { path } => path,
    };
    ensure_project_dir(path)?;
    match action {
        ManageAction::Health { path, json } => {
            let report = falcon::manage::health::generate_health_report(&path)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::manage::health::print_health_report(&report);
            }
        }
        ManageAction::Deps { path } => {
            let report = falcon::manage::deps::analyze_dependencies(&path)?;
            falcon::manage::deps::print_dep_report(&report);
        }
        ManageAction::Arch { path, json } => {
            let report = falcon::manage::architect::analyze_architecture(&path)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                falcon::manage::architect::print_arch_report(&report);
            }
        }
        ManageAction::Maint { path } => {
            let report = falcon::manage::maintenance::analyze_maintenance(&path)?;
            falcon::manage::maintenance::print_maintenance_report(&report);
        }
        ManageAction::Build { path } => {
            let report = falcon::manage::build_opt::analyze_build(&path)?;
            falcon::manage::build_opt::print_build_report(&report);
        }
        ManageAction::All { path } => {
            let health = falcon::manage::health::generate_health_report(&path)?;
            falcon::manage::health::print_health_report(&health);

            let deps = falcon::manage::deps::analyze_dependencies(&path)?;
            falcon::manage::deps::print_dep_report(&deps);

            let arch = falcon::manage::architect::analyze_architecture(&path)?;
            falcon::manage::architect::print_arch_report(&arch);

            let maint = falcon::manage::maintenance::analyze_maintenance(&path)?;
            falcon::manage::maintenance::print_maintenance_report(&maint);

            let build = falcon::manage::build_opt::analyze_build(&path)?;
            falcon::manage::build_opt::print_build_report(&build);
        }
    }
    Ok(())
}

pub(crate) fn handle_cloud(action: CloudAction) -> Result<()> {
    let root = match &action {
        CloudAction::Init { path, .. }
        | CloudAction::AddProject { path, .. }
        | CloudAction::Dashboard { path } => path,
    };
    falcon::platform::require_dir(root)?;
    match action {
        CloudAction::Init { team, path } => {
            falcon::platform::cloud::init_cloud(&path, &team)?;
            println!(
                "  {} Cloud initialized for team '{}'",
                "✓".green().bold(),
                team
            );
        }
        CloudAction::AddProject {
            name,
            project_path,
            path,
        } => {
            falcon::platform::require_dir(Path::new(&project_path))?;
            falcon::platform::cloud::register_project(&path, &name, &project_path)?;
            println!("  {} Project '{}' registered", "✓".green().bold(), name);
        }
        CloudAction::Dashboard { path } => {
            let dashboard = falcon::platform::cloud::generate_dashboard(&path)?;
            falcon::platform::cloud::print_dashboard(&dashboard);
        }
    }
    Ok(())
}

pub(crate) fn handle_enterprise(action: EnterpriseAction) -> Result<()> {
    let root = match &action {
        EnterpriseAction::Init { path }
        | EnterpriseAction::Check { path }
        | EnterpriseAction::Compliance { path, .. }
        | EnterpriseAction::Audit { path, .. } => path,
    };
    falcon::platform::require_dir(root)?;
    match action {
        EnterpriseAction::Init { path } => {
            let policies = falcon::platform::enterprise::default_policies();
            falcon::platform::enterprise::save_policies(&path, &policies)?;
            println!(
                "  {} Enterprise policies initialized ({} policies)",
                "✓".green().bold(),
                policies.policies.len()
            );
            falcon::platform::enterprise::record_audit(
                &path,
                "system",
                "init",
                "policies",
                "Default enterprise policies created",
            )?;
        }
        EnterpriseAction::Check { path } => {
            let results = falcon::platform::enterprise::check_policies(&path)?;
            falcon::platform::enterprise::print_policy_results(&results);
            falcon::platform::enterprise::record_audit(
                &path,
                "system",
                "policy-check",
                "project",
                &format!(
                    "{} passed, {} failed",
                    results.iter().filter(|r| r.passed).count(),
                    results.iter().filter(|r| !r.passed).count()
                ),
            )?;
            if falcon::platform::enterprise::has_blocking_failure(&results) {
                process::exit(1);
            }
        }
        EnterpriseAction::Compliance { path, output } => {
            let report = falcon::platform::enterprise::generate_compliance_report(&path)?;
            match output {
                Some(out) => {
                    std::fs::write(&out, &report).map_err(|e| {
                        anyhow::anyhow!("Cannot write report to {}: {}", out.display(), e)
                    })?;
                    println!(
                        "  {} Compliance report written to {}",
                        "✓".green().bold(),
                        out.display()
                    );
                }
                None => print!("{}", report),
            }
        }
        EnterpriseAction::Audit { path, last } => {
            let log = falcon::platform::enterprise::load_audit_log(&path)?;
            println!();
            println!(
                "  {} Audit Log ({} entries)",
                "falcon".bright_cyan().bold(),
                log.entries.len()
            );
            println!();
            for entry in log.entries.iter().rev().take(last) {
                println!(
                    "  {} {} {} → {} ({})",
                    entry.timestamp.dimmed(),
                    entry.user.bright_white(),
                    entry.action.bright_yellow(),
                    entry.target,
                    entry.details.dimmed()
                );
            }
            println!();
        }
    }
    Ok(())
}

pub(crate) fn handle_community(action: CommunityAction) -> Result<()> {
    match action {
        CommunityAction::Request {
            name,
            desc,
            category,
            path,
        } => {
            let id = falcon::community::submit_rule_request(&path, &name, &desc, &category)?;
            println!(
                "  {} Rule request submitted: {} ({})",
                "✓".green().bold(),
                name,
                id
            );
        }
        CommunityAction::Vote { id, path } => {
            let votes = falcon::community::vote_rule_request(&path, &id)?;
            println!(
                "  {} Voted on {}. Total votes: {}",
                "✓".green().bold(),
                id,
                votes
            );
        }
        CommunityAction::Requests { path } => {
            let data = falcon::community::load_community(&path)?;
            falcon::community::print_rule_requests(&data.rule_requests);
        }
        CommunityAction::Contributed => {
            let rules = falcon::community::contributed_rules();
            falcon::community::print_contributed_rules(&rules);
        }
    }
    Ok(())
}
