use anyhow::Result;
use colored::Colorize;
use falcon::config::{FalconConfig, Severity};
use falcon::incremental::baseline::Baseline;
use falcon::incremental::cache::AnalysisCache;
use falcon::incremental::dep_graph::DependencyGraph;
use falcon::reporters::checkstyle::CheckstyleReporter;
use falcon::reporters::codeclimate::CodeClimateReporter;
use falcon::reporters::console::ConsoleReporter;
use falcon::reporters::html::HtmlReporter;
use falcon::reporters::json::JsonReporter;
use falcon::reporters::sarif::SarifReporter;
use falcon::reporters::sonar::SonarReporter;
use falcon::reporters::Reporter;
use falcon::Falcon;
use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};

mod cli_args;
mod command_dispatch;
mod handlers;
use cli_args::*;
use command_dispatch::run;
use handlers::*;

/// Shadows `std::process` for this binary: `process::exit` records the
/// command in the session log first (see `falcon::session_log::cli`).
mod process {
    pub fn exit(code: i32) -> ! {
        falcon::session_log::cli::exit(code)
    }
}

fn main() {
    // Windows' 1 MB main-thread stack is too small for Falcon's CLI.
    falcon::big_stack::run(cli_main);
}

fn cli_main() {
    env_logger::init();
    let mut args: Vec<String> = env::args().collect();
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h" | "help") {
        print_compact_help();
        return;
    }
    if args.len() == 2 && args[1] == "--legacy-help" {
        let _ = <Cli as clap::CommandFactory>::command().print_help();
        println!();
        return;
    }
    if args.len() == 3 && args[1] == "x" && matches!(args[2].as_str(), "--help" | "-h" | "help") {
        print!("{}", x_help());
        return;
    }
    if args.len() == 2 && args[1] == "x" {
        // Same answer as clap gives for a missing subcommand: help on stderr,
        // exit 2. Clap's own `x` help lists only a handful of the commands.
        eprint!("{}", x_help());
        process::exit(2);
    }
    if args.len() > 2 && args[1] == "x" {
        args.remove(1);
    } else if let Some(command) = args.get(1).and_then(|arg| legacy_replacement(arg)) {
        eprintln!(
            "`falcon {}` is deprecated; use `falcon {}`. This legacy command will be removed in v1.0.",
            args[1], command
        );
    }
    let cli = parse_and_begin_session(&args);
    let outcome = run(cli);
    falcon::session_log::cli::end(outcome.as_ref().err().map(|e| format!("{e:#}")));
    if let Err(e) = outcome {
        eprintln!("{}: {}", "error".red(), e);
        process::exit(1);
    }
}

/// `Cli::parse_from`, also starting the session-log record of this command.
fn parse_and_begin_session(args: &[String]) -> Cli {
    use clap::{CommandFactory, FromArgMatches};
    let mut command = Cli::command();
    let matches = command
        .try_get_matches_from_mut(args)
        .unwrap_or_else(|e| e.exit());
    falcon::session_log::cli::begin(args, &command, &matches);
    Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.format(&mut command).exit())
}

fn legacy_replacement(command: &str) -> Option<&'static str> {
    match command {
        "check" | "fix" | "score" | "x" | "help" => None,
        "analyze" => Some("check"),
        "ai-score" => Some("score"),
        "pr-comment" => Some("review --format gh"),
        other => Some(match other {
            "metrics" => "x metrics",
            "smells" => "x smells",
            "check-unused-code" => "x check-unused-code",
            "check-unused-files" => "x check-unused-files",
            "check-dependencies" => "x check-dependencies",
            "check-cycles" => "x check-cycles",
            "check-unused-params" => "x check-unused-params",
            "check-dead-code" => "x check-dead-code",
            "check-unused-l10n" => "x check-unused-l10n",
            "check-promoted-deps" => "x check-promoted-deps",
            "upgrade-check" => "x upgrade-check",
            "check-platform" => "x check-platform",
            "check-codegen" => "x check-codegen",
            "check-perf" => "x check-perf",
            "check-unused-confidence" => "x check-unused-confidence",
            "check-layers" => "x check-layers",
            "check-imports" => "x check-imports",
            "cognitive-complexity" => "x cognitive-complexity",
            "check-widgets" => "x check-widgets",
            "check-async" => "x check-async",
            "codebase-intel" => "x codebase-intel",
            "ai-report" => "x ai-report",
            "provenance" => "x provenance",
            "ai-profile" => "x ai-profile",
            "discover-rules" => "x discover-rules",
            "predict" => "x predict",
            "drift" => "x drift",
            "conventions" => "x conventions",
            "compare" => "x compare",
            "compare-reports" => "x compare-reports",
            "compare-branches" => "x compare-branches",
            "history" => "x history",
            "dashboard" => "x dashboard",
            "trends" => "x trends",
            "rule-impact" => "x rule-impact",
            "benchmark" => "x benchmark",
            "benchmark-db" => "x benchmark-db",
            "score-track" => "x score-track",
            "perf-track" => "x perf-track",
            "fix-track" => "x fix-track",
            "self-tune" => "x self-tune",
            "learn" => "x learn",
            "cloud" => "x cloud",
            "enterprise" => "x enterprise",
            "marketplace" => "x marketplace",
            "certify" => "x certify",
            "partners" => "x partners",
            "watch" => "x watch",
            "run" => "x run",
            "flutter" => "x flutter",
            "fvm" => "x fvm",
            "runtime-check" => "x runtime-check",
            "live" => "x live",
            "devtools" => "x devtools",
            "manage" => "x manage",
            "plugin" => "x plugin",
            "export" => "x export",
            "webhook" => "x webhook",
            "migrate-from-dcm" => "x migrate-from-dcm",
            "feature-gap" => "x feature-gap",
            "showcase" => "x showcase",
            "community" => "x community",
            "mcp" => "x mcp",
            "api" => "x api",
            "init" => "x init",
            "agents" => "x agents",
            "ai" => "x ai",
            "update" => "x update",
            "baseline" => "x baseline",
            "validate" => "x validate",
            "explain" => "x explain",
            "preset" => "x preset",
            "rule-docs" => "x rule-docs",
            "stability-contract" => "x stability-contract",
            "deprecation-status" => "x deprecation-status",
            "suppress" => "x suppress",
            "asset-audit" => "x asset-audit",
            "theme-audit" => "x theme-audit",
            "l10n-coverage" => "x l10n-coverage",
            "deeplink-validate" => "x deeplink-validate",
            "animation-audit" => "x animation-audit",
            "golden-gen" => "x golden-gen",
            "dep-graph" => "x dep-graph",
            "workspace" => "x workspace",
            "docs" => "x docs",
            "vuln-scan" => "x vuln-scan",
            "refactor-sim" => "x refactor-sim",
            "test-gen" => "x test-gen",
            _ => return None,
        }),
    }
}

fn print_compact_help() {
    println!(
        "Falcon — Rust-powered static analysis for Flutter/Dart\n\nUsage: falcon <COMMAND>\n\nCommands:\n  review  Review code changes\n  check   Run project checks and static analysis\n  fix     Auto-fix lint issues\n  score   AI Code Quality Score\n  x       Experimental / extended commands\n\nOptions:\n  -h, --help         Print help\n      --legacy-help  Print legacy command help\n  -V, --version      Print version"
    );
}

fn x_help() -> String {
    const COMMANDS: &[&str] = &[
        "metrics",
        "smells",
        "check-unused-code",
        "check-unused-files",
        "check-dependencies",
        "check-cycles",
        "check-unused-params",
        "check-dead-code",
        "check-unused-l10n",
        "check-promoted-deps",
        "upgrade-check",
        "check-platform",
        "check-codegen",
        "check-perf",
        "check-unused-confidence",
        "check-layers",
        "check-imports",
        "cognitive-complexity",
        "check-widgets",
        "check-async",
        "codebase-intel",
        "ai-report",
        "provenance",
        "ai-profile",
        "discover-rules",
        "predict",
        "drift",
        "conventions",
        "compare",
        "compare-reports",
        "compare-branches",
        "history",
        "dashboard",
        "trends",
        "rule-impact",
        "benchmark",
        "benchmark-db",
        "score-track",
        "perf-track",
        "fix-track",
        "self-tune",
        "learn",
        "cloud",
        "enterprise",
        "marketplace",
        "certify",
        "partners",
        "watch",
        "run",
        "flutter",
        "fvm",
        "runtime-check",
        "verify",
        "flow",
        "qr-check",
        "live",
        "devtools",
        "manage",
        "plugin",
        "export",
        "webhook",
        "migrate-from-dcm",
        "feature-gap",
        "showcase",
        "community",
        "mcp",
        "session",
        "api",
        "init",
        "agents",
        "ai",
        "update",
        "baseline",
        "validate",
        "explain",
        "preset",
        "rule-docs",
        "stability-contract",
        "deprecation-status",
        "suppress",
        "asset-audit",
        "theme-audit",
        "l10n-coverage",
        "deeplink-validate",
        "animation-audit",
        "golden-gen",
        "dep-graph",
        "workspace",
        "docs",
        "vuln-scan",
        "refactor-sim",
        "test-gen",
    ];
    let mut help = String::from(
        "Experimental / extended commands\n\nUsage: falcon x <COMMAND>\n\nCommands:\n",
    );
    for command in COMMANDS {
        help.push_str(&format!("  {command}\n"));
    }
    help.push_str("\nOptions:\n  -h, --help  Print help\n");
    help
}
