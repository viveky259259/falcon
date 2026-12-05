//! Run a flow's steps in order against one app and record what happened.
//!
//! The runner knows nothing about the VM Service: it drives a
//! [`StepExecutor`], so tests use a fake and each run targets exactly one
//! app (see [`super::vm::VmExecutor`]). Running a flow on several devices is
//! one run per device, each with its own executor.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::spec::{Flow, Step};
use super::vars::Vars;
use crate::runtime::interact::Finder;

/// Does the work of each step against one app.
#[allow(async_fn_in_trait)]
pub trait StepExecutor {
    /// Perform `step` (variables already substituted). Screenshot steps are
    /// handled by the runner through [`StepExecutor::screenshot`].
    async fn run(&mut self, step: &Step) -> Result<()>;

    /// Write a PNG of the screen to `path`.
    async fn screenshot(&mut self, path: &Path) -> Result<()>;

    /// Widgets on screen that look like `finder`, best first, for a step
    /// whose selector missed.
    async fn near_matches(&mut self, finder: &Finder) -> Result<Vec<Value>>;
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    /// Keep going after a failed step instead of skipping the rest.
    pub continue_on_failure: bool,
    /// Where screenshot steps and failure screenshots are written.
    pub screenshot_dir: PathBuf,
    /// Take a screenshot when a step fails.
    pub screenshot_on_failure: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Passed,
    Failed,
    Skipped,
}

/// One row of the report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepResult {
    /// 1-based position in the flow.
    pub index: usize,
    pub action: String,
    /// The step's `name`, or the action and its arguments, secrets masked.
    pub name: String,
    pub status: StepStatus,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// On a missed selector: what is on screen that looks like it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub near_matches: Vec<Value>,
    /// The PNG a screenshot step wrote, or the one taken on failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
}

/// The whole run: overall pass/fail and one row per step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowResult {
    pub flow: String,
    pub passed: bool,
    /// The app the flow ran against (VM Service URI).
    pub target: String,
    pub duration_ms: u64,
    pub summary: Summary,
    pub steps: Vec<StepResult>,
}

impl FlowResult {
    /// The first failed step, if any.
    pub fn first_failure(&self) -> Option<&StepResult> {
        self.steps.iter().find(|s| s.status == StepStatus::Failed)
    }
}

/// Run every step of `flow` in order. Stops at the first failure (the rest
/// are reported as skipped) unless `continue_on_failure` is set in the
/// options or the flow. Nothing reported contains a secret's value.
pub async fn run_flow<E: StepExecutor>(
    flow: &Flow,
    vars: &Vars,
    exec: &mut E,
    opts: &RunOptions,
    target: &str,
) -> FlowResult {
    let started = Instant::now();
    let keep_going = opts.continue_on_failure || flow.continue_on_failure;
    let mut steps = Vec::with_capacity(flow.steps.len());
    let mut failed = false;
    for (i, flow_step) in flow.steps.iter().enumerate() {
        let index = i + 1;
        let name = match &flow_step.name {
            Some(n) => vars.display(n),
            None => format!(
                "{} {}",
                flow_step.step.kind(),
                vars.display(&flow_step.step.args_json())
            ),
        };
        let mut row = StepResult {
            index,
            action: flow_step.step.kind().to_string(),
            name: vars.mask(&name),
            status: StepStatus::Skipped,
            duration_ms: 0,
            error: None,
            near_matches: Vec::new(),
            screenshot: None,
        };
        if failed && !keep_going {
            steps.push(row);
            continue;
        }
        let step_started = Instant::now();
        let outcome = run_one(&flow_step.step, vars, exec, opts, index).await;
        row.duration_ms = step_started.elapsed().as_millis() as u64;
        match outcome {
            Ok(shot) => {
                row.status = StepStatus::Passed;
                row.screenshot = shot.map(|p| p.display().to_string());
            }
            Err((resolved, e)) => {
                failed = true;
                row.status = StepStatus::Failed;
                row.error = Some(vars.mask(&format!("{e:#}")));
                diagnose(&mut row, resolved.as_deref(), exec, opts).await;
                for m in &mut row.near_matches {
                    vars.mask_value(m);
                }
            }
        }
        steps.push(row);
    }
    let count = |s: StepStatus| steps.iter().filter(|r| r.status == s).count();
    let summary = Summary {
        total: steps.len(),
        passed: count(StepStatus::Passed),
        failed: count(StepStatus::Failed),
        skipped: count(StepStatus::Skipped),
    };
    FlowResult {
        flow: vars.mask(&flow.name),
        passed: summary.failed == 0,
        target: target.to_string(),
        duration_ms: started.elapsed().as_millis() as u64,
        summary,
        steps,
    }
}

/// Substitute variables and run one step. Returns the screenshot a
/// screenshot step wrote; on failure, the resolved step (if variables
/// resolved) so the caller can look for near matches.
async fn run_one<E: StepExecutor>(
    step: &Step,
    vars: &Vars,
    exec: &mut E,
    opts: &RunOptions,
    index: usize,
) -> std::result::Result<Option<PathBuf>, (Option<Box<Step>>, anyhow::Error)> {
    let resolved = step
        .map_strings(&|s| vars.substitute(s))
        .map_err(|e| (None, e))?;
    let result = match step {
        Step::Screenshot(shot) => {
            // Named from the unresolved name, so a secret never reaches a path.
            let stem = vars.display(shot.name.as_deref().unwrap_or("step"));
            let path = opts
                .screenshot_dir
                .join(format!("{index:02}-{}.png", slug(&stem)));
            exec.screenshot(&path).await.map(|()| Some(path))
        }
        _ => exec.run(&resolved).await.map(|()| None),
    };
    result.map_err(|e| (Some(Box::new(resolved)), e))
}

/// Fill in near matches and a failure screenshot. Neither may hide the
/// step's own error, so if either fails it is left out.
async fn diagnose<E: StepExecutor>(
    row: &mut StepResult,
    resolved: Option<&Step>,
    exec: &mut E,
    opts: &RunOptions,
) {
    if let Some(finder) = resolved.and_then(Step::finder) {
        row.near_matches = exec.near_matches(finder).await.unwrap_or_default();
    }
    if opts.screenshot_on_failure && row.action != "screenshot" {
        let path = opts
            .screenshot_dir
            .join(format!("{:02}-failure.png", row.index));
        if exec.screenshot(&path).await.is_ok() {
            row.screenshot = Some(path.display().to_string());
        }
    }
}

/// A file-name-safe version of `s`.
pub fn slug(s: &str) -> String {
    let slug: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(60)
        .collect();
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "step".to_string()
    } else {
        slug.to_string()
    }
}
