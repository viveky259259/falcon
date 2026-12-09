//! Flows: run a whole multi-step check against a running app in one call
//! and get one compact report.
//!
//! A flow (see [`spec`] for the format) is a list of steps: tap, long_press,
//! type, scroll, back, wait_for, assert_visible, assert_not_visible,
//! assert_text, screenshot, reload and deeplink. [`runner::run_flow`] runs them in
//! order against one app through a [`runner::StepExecutor`]; [`vm`] is the
//! executor for a debug app reached over its VM Service. The result renders
//! as JSON or, through [`junit`], as JUnit XML for CI.
//!
//! One run drives one app. Several devices means one [`vm::FlowTarget`] and
//! one run per device.

pub mod junit;
pub mod near;
pub mod runner;
pub mod spec;
pub mod vars;
pub mod vm;

#[cfg(test)]
mod tests;

use anyhow::{bail, Result};
use std::collections::BTreeMap;

pub use runner::{run_flow, FlowResult, RunOptions, StepExecutor, StepResult, StepStatus};
pub use spec::{from_value, load, parse, Flow, Format, Step};
pub use vars::Vars;
pub use vm::{FlowTarget, LinkOpener, LinkOutcome, VmExecutor};

/// Resolve a flow's variables (overrides, then environment, then values)
/// and check that every `${VAR}` its steps use is defined, so a typo is
/// reported before anything touches the app.
pub fn prepare_vars(flow: &Flow, overrides: &BTreeMap<String, String>) -> Result<Vars> {
    let vars = Vars::resolve(&flow.vars, overrides, &|name| std::env::var(name).ok())?;
    let missing = flow.undefined_vars(&|name| vars.is_defined(name));
    if !missing.is_empty() {
        bail!(
            "The flow uses undefined variable(s): {}. Define them under `vars` or pass --var NAME=value",
            missing.join(", ")
        );
    }
    Ok(vars)
}

/// Parse `NAME=value` pairs (from `--var`).
pub fn parse_var_overrides(pairs: &[String]) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for pair in pairs {
        let Some((name, value)) = pair.split_once('=') else {
            bail!("--var takes NAME=value, got `{pair}`");
        };
        if !spec::is_var_name(name) {
            bail!("Invalid variable name `{name}` in --var (use letters, digits and _)");
        }
        out.insert(name.to_string(), value.to_string());
    }
    Ok(out)
}

/// Connect to `target` and run `flow` on it. Fails only when the app can't
/// be reached; a failed step is reported in the result.
pub async fn run_on_target(
    flow: &Flow,
    vars: &Vars,
    target: FlowTarget,
    opts: &RunOptions,
) -> Result<FlowResult> {
    run_on_target_with(flow, vars, target, opts, None).await
}

/// [`run_on_target`], with `deeplink` steps opened by `opener`.
pub async fn run_on_target_with(
    flow: &Flow,
    vars: &Vars,
    target: FlowTarget,
    opts: &RunOptions,
    opener: Option<LinkOpener>,
) -> Result<FlowResult> {
    let uri = target.uri.clone();
    let mut exec = VmExecutor::connect(target).await?.with_link_opener(opener);
    Ok(run_flow(flow, vars, &mut exec, opts, &uri).await)
}
