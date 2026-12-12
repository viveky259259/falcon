//! Snapshot history listing and branch-vs-branch comparison via git worktrees.

use super::{compare_snapshots, generate_html_comparison, print_comparison};
use crate::config::FalconConfig;
use crate::dashboard::snapshot::AnalysisSnapshot;
use crate::Falcon;
use colored::Colorize;
use std::path::{Path, PathBuf};

pub fn list_history(root: &Path) -> anyhow::Result<()> {
    let history = crate::dashboard::snapshot::load_history(root)?;
    if history.is_empty() {
        println!(
            "  📭 No analysis history found. Run {} to start recording.",
            "falcon check".bright_blue()
        );
        return Ok(());
    }

    println!();
    println!(
        "  🦅 {} {}",
        "falcon".bright_blue().bold(),
        "Analysis History".bold()
    );
    println!("  {} {} run(s) stored", "📦".dimmed(), history.len());
    println!();
    println!(
        "  {:<4} {:<22}  {:<12} {:>7} {:>7} {:>8} {:>8}",
        "#".dimmed(),
        "🕐 Timestamp".dimmed(),
        "🌿 Branch".dimmed(),
        "📁".dimmed(),
        "💚".dimmed(),
        "⚡".dimmed(),
        "🔗".dimmed()
    );
    println!("  {}", "─".repeat(80).dimmed());

    for (i, snap) in history.iter().enumerate().rev() {
        let branch = snap.branch.as_deref().unwrap_or("—");
        // Truncate on a char boundary: byte slicing panicked on branch
        // names with multi-byte characters (e.g. `feat/ab-日本語`).
        let branch_display: String = branch.chars().take(10).collect();
        let commit = snap.commit_hash.as_deref().unwrap_or("—");
        let health_colored = if snap.health_score >= 80.0 {
            format!("{:.0}", snap.health_score).green().to_string()
        } else if snap.health_score >= 50.0 {
            format!("{:.0}", snap.health_score).yellow().to_string()
        } else {
            format!("{:.0}", snap.health_score).red().to_string()
        };

        println!(
            "  {:<4} {:<22}  {:<12} {:>7} {:>7} {:>8} {:>8}",
            format!("#{}", i + 1).dimmed(),
            snap.timestamp,
            branch_display,
            snap.file_count,
            health_colored,
            snap.issues.total,
            commit
        );
    }
    println!();
    println!(
        "  💡 {} Use {} to compare two runs.",
        "tip:".dimmed(),
        "falcon x compare-reports <path> --run1 N --run2 M".bright_blue()
    );
    println!(
        "     {} Use {} to compare branches.",
        "   ".dimmed(),
        "falcon x compare-branches <path> --base main --branch dev".bright_blue()
    );
    println!();
    Ok(())
}

fn git(root: &Path, args: &[&str]) -> anyhow::Result<String> {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        anyhow::bail!(
            "git {} failed: {}",
            args.first().copied().unwrap_or_default(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Resolve a user-supplied branch or revision to a commit id.
/// Refuse a path that does not exist or is not inside a git work tree, so the
/// user is not told their branch name is unknown.
fn ensure_git_work_tree(root: &Path) -> anyhow::Result<()> {
    if !root.is_dir() {
        anyhow::bail!("project path {} is not a directory", root.display());
    }
    if git(root, &["rev-parse", "--is-inside-work-tree"])
        .ok()
        .as_deref()
        != Some("true")
    {
        anyhow::bail!("{} is not inside a git repository", root.display());
    }
    Ok(())
}

fn resolve_commit(root: &Path, rev: &str) -> anyhow::Result<String> {
    let rev = crate::git_ref::validate(rev)?;
    git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("{rev}^{{commit}}"),
        ],
    )
    .map_err(|_| anyhow::anyhow!("Unknown branch or revision '{}'", rev))
}

/// A detached `git worktree` in a temporary directory, removed on drop, so
/// comparing branches never touches the user's checkout or stash.
struct TempWorktree {
    repo: PathBuf,
    dir: PathBuf,
}

impl TempWorktree {
    fn create(repo: &Path, commit: &str) -> anyhow::Result<Self> {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let dir =
            std::env::temp_dir().join(format!("falcon-compare-{}-{}", std::process::id(), unique));
        let dir_text = dir.to_string_lossy().to_string();
        git(
            repo,
            &["worktree", "add", "--detach", "--quiet", &dir_text, commit],
        )?;
        Ok(Self {
            repo: repo.to_path_buf(),
            dir,
        })
    }
}

impl Drop for TempWorktree {
    fn drop(&mut self) {
        let dir_text = self.dir.to_string_lossy().to_string();
        if git(&self.repo, &["worktree", "remove", "--force", &dir_text]).is_err() {
            let _ = std::fs::remove_dir_all(&self.dir);
            let _ = git(&self.repo, &["worktree", "prune"]);
        }
    }
}

/// Analyze `rev` in a temporary worktree and label the snapshot with `rev`.
fn analyze_revision(
    root: &Path,
    rev: &str,
    config: &FalconConfig,
) -> anyhow::Result<AnalysisSnapshot> {
    let commit = resolve_commit(root, rev)?;
    // Analyze the same sub-directory of the repository that `root` names.
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let worktree = TempWorktree::create(root, &commit)?;
    let target = worktree.dir.join(&prefix);
    let mut snapshot = analyze_current(&target, config)?;
    snapshot.branch = Some(rev.to_string());
    Ok(snapshot)
}

fn analyze_current(root: &Path, config: &FalconConfig) -> anyhow::Result<AnalysisSnapshot> {
    let falcon = Falcon::new(config.clone())?;
    let report = falcon.analyze(root)?;
    Ok(AnalysisSnapshot::capture(&report, root))
}

pub fn compare_branches(
    root: &Path,
    base: &str,
    branch: &str,
    config: &FalconConfig,
    html_out: &Path,
) -> anyhow::Result<()> {
    // Fail fast on a bad path or revision before spending time on analysis.
    ensure_git_work_tree(root)?;
    resolve_commit(root, base)?;
    resolve_commit(root, branch)?;

    // Each side is analyzed in its own temporary worktree; the user's
    // checkout, index and stash are never touched.
    println!("  🔬 Analyzing {}...", base.bright_cyan());
    let snap_base = analyze_revision(root, base, config)?;
    println!(
        "    ✅ {} 📁 {} files  ⚡ {} issues  💚 {:.0} health",
        base.bright_cyan(),
        snap_base.file_count,
        snap_base.issues.total,
        snap_base.health_score
    );
    if let Err(e) = crate::dashboard::snapshot::save_snapshot(root, &snap_base) {
        log::debug!("Could not save base snapshot: {}", e);
    }

    println!("  🔬 Analyzing {}...", branch.bright_cyan());
    let snap_branch = analyze_revision(root, branch, config)?;
    println!(
        "    ✅ {} 📁 {} files  ⚡ {} issues  💚 {:.0} health",
        branch.bright_cyan(),
        snap_branch.file_count,
        snap_branch.issues.total,
        snap_branch.health_score
    );
    if let Err(e) = crate::dashboard::snapshot::save_snapshot(root, &snap_branch) {
        log::debug!("Could not save branch snapshot: {}", e);
    }
    println!();

    // Compare
    let result = compare_snapshots(&snap_base, &snap_branch);
    print_comparison(&result);
    generate_html_comparison(&result, html_out)?;

    println!(
        "  💾 Both snapshots saved to history. Use {} to view.",
        "falcon x history".bright_blue()
    );
    println!();

    Ok(())
}
