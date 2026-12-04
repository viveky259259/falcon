//! Step sequencing, with a fake executor so no device is needed.

use super::*;
use crate::runtime::interact::Finder;
use anyhow::anyhow;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Records every call; fails the steps whose kind is listed in `fail`.
#[derive(Default)]
struct Fake {
    calls: Vec<String>,
    fail: Vec<&'static str>,
    error: String,
    screenshot_fails: bool,
}

impl StepExecutor for Fake {
    async fn run(&mut self, step: &Step) -> anyhow::Result<()> {
        self.calls
            .push(format!("{} {}", step.kind(), step.args_json()));
        if self.fail.contains(&step.kind()) {
            return Err(anyhow!("{}", self.error));
        }
        Ok(())
    }

    async fn screenshot(&mut self, path: &Path) -> anyhow::Result<()> {
        self.calls.push(format!("screenshot {}", path.display()));
        if self.screenshot_fails {
            return Err(anyhow!("no rasterizer"));
        }
        Ok(())
    }

    async fn near_matches(&mut self, finder: &Finder) -> anyhow::Result<Vec<Value>> {
        self.calls
            .push(format!("near {}", finder.text.clone().unwrap_or_default()));
        Ok(vec![
            json!({"type": "Text", "label": finder.text.clone().unwrap_or_default()}),
        ])
    }
}

fn opts() -> RunOptions {
    RunOptions {
        continue_on_failure: false,
        screenshot_dir: PathBuf::from("shots"),
        screenshot_on_failure: true,
    }
}

const FLOW: &str = r#"
name: login
vars:
  EMAIL: demo@example.com
  PASSWORD: { value: hunter2, secret: true }
steps:
  - tap: { find: { text: Sign in } }
  - type: { find: { key: password }, text: "${PASSWORD}" }
  - assert_text: { find: { text: "${PASSWORD}" }, equals: "${EMAIL}" }
  - screenshot: home
  - back
"#;

fn flow_and_vars() -> (Flow, Vars) {
    let flow = parse(FLOW, Format::Yaml).unwrap();
    let vars = prepare_vars(&flow, &BTreeMap::new()).unwrap();
    (flow, vars)
}

async fn run(fake: &mut Fake, opts: &RunOptions) -> FlowResult {
    let (flow, vars) = flow_and_vars();
    run_flow(&flow, &vars, fake, opts, "ws://app").await
}

#[tokio::test]
async fn a_passing_flow_runs_every_step_in_order() {
    let mut fake = Fake::default();
    let result = run(&mut fake, &opts()).await;
    assert!(result.passed, "{result:?}");
    assert_eq!(result.summary.total, 5);
    assert_eq!(result.summary.passed, 5);
    assert_eq!(
        fake.calls,
        vec![
            r#"tap {"find":{"text":"Sign in"}}"#,
            r#"type {"find":{"key":"password"},"submit":false,"text":"hunter2"}"#,
            r#"assert_text {"equals":"demo@example.com","find":{"text":"hunter2"}}"#,
            format!("screenshot {}", shot("04-home.png")).as_str(),
            "back {}",
        ]
    );
    assert_eq!(
        result.steps[3].screenshot.as_deref(),
        Some(shot("04-home.png").as_str())
    );
    assert_eq!(result.target, "ws://app");
}

#[tokio::test]
async fn stops_at_the_first_failure_and_skips_the_rest() {
    let mut fake = Fake {
        fail: vec!["type"],
        error: "No widget on screen matches {\"key\":\"password\"}".into(),
        ..Fake::default()
    };
    let result = run(&mut fake, &opts()).await;
    assert!(!result.passed);
    let statuses: Vec<StepStatus> = result.steps.iter().map(|s| s.status).collect();
    assert_eq!(
        statuses,
        vec![
            StepStatus::Passed,
            StepStatus::Failed,
            StepStatus::Skipped,
            StepStatus::Skipped,
            StepStatus::Skipped,
        ]
    );
    assert_eq!(result.summary.failed, 1);
    assert_eq!(result.summary.skipped, 3);
    let failed = result.first_failure().unwrap();
    assert_eq!(failed.index, 2);
    assert!(failed.error.as_deref().unwrap().contains("No widget"));
    assert_eq!(
        failed.screenshot.as_deref(),
        Some(shot("02-failure.png").as_str())
    );
    // No step after the failure reached the app.
    assert!(!fake.calls.iter().any(|c| c.starts_with("back")));
}

#[tokio::test]
async fn continue_on_failure_runs_everything() {
    let mut fake = Fake {
        fail: vec!["tap"],
        error: "covered".into(),
        ..Fake::default()
    };
    let opts = RunOptions {
        continue_on_failure: true,
        ..opts()
    };
    let result = run(&mut fake, &opts).await;
    assert!(!result.passed);
    assert_eq!(result.summary.failed, 1);
    assert_eq!(result.summary.passed, 4);
    assert!(fake.calls.iter().any(|c| c.starts_with("back")));
}

#[tokio::test]
async fn the_flow_file_can_ask_to_continue_on_failure() {
    let mut flow = parse(FLOW, Format::Yaml).unwrap();
    flow.continue_on_failure = true;
    let vars = prepare_vars(&flow, &BTreeMap::new()).unwrap();
    let mut fake = Fake {
        fail: vec!["tap"],
        ..Fake::default()
    };
    let result = run_flow(&flow, &vars, &mut fake, &opts(), "ws://app").await;
    assert_eq!(result.summary.skipped, 0);
}

#[tokio::test]
async fn a_missed_selector_lists_near_matches_with_secrets_masked() {
    let mut fake = Fake {
        fail: vec!["assert_text"],
        error: "No widget on screen matches {\"text\":\"hunter2\"}".into(),
        screenshot_fails: true,
        ..Fake::default()
    };
    let result = run(&mut fake, &opts()).await;
    let failed = result.first_failure().unwrap();
    assert_eq!(failed.index, 3);
    assert_eq!(
        failed.near_matches,
        vec![json!({"type": "Text", "label": "***"})]
    );
    assert_eq!(failed.screenshot, None, "a failed capture is left out");
    let text = serde_json::to_string(&result).unwrap();
    assert!(!text.contains("hunter2"), "{text}");
    assert!(
        text.contains(
            r#"type {\"find\":{\"key\":\"password\"},\"submit\":false,\"text\":\"***\"}"#
        ),
        "{text}"
    );
}

#[tokio::test]
async fn no_failure_screenshot_when_disabled() {
    let mut fake = Fake {
        fail: vec!["back"],
        ..Fake::default()
    };
    let opts = RunOptions {
        screenshot_on_failure: false,
        ..opts()
    };
    let result = run(&mut fake, &opts).await;
    let failed = result.first_failure().unwrap();
    assert_eq!(failed.index, 5);
    assert!(failed.near_matches.is_empty(), "back has no selector");
    assert_eq!(failed.screenshot, None);
    assert_eq!(
        fake.calls
            .iter()
            .filter(|c| c.starts_with("screenshot"))
            .count(),
        1
    );
}

#[tokio::test]
async fn a_named_step_keeps_its_name_and_secret_screenshot_names_are_masked() {
    let flow = from_value(json!({
        "name": "n",
        "vars": {"S": {"value": "topsecret", "secret": true}},
        "steps": [
            {"name": "log in as ${S}", "back": {}},
            {"screenshot": {"name": "after ${S}"}}
        ]
    }))
    .unwrap();
    let vars = prepare_vars(&flow, &BTreeMap::new()).unwrap();
    let mut fake = Fake::default();
    let result = run_flow(&flow, &vars, &mut fake, &opts(), "t").await;
    assert_eq!(result.steps[0].name, "log in as ***");
    assert_eq!(
        result.steps[1].screenshot.as_deref(),
        Some(shot("02-after.png").as_str())
    );
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains("topsecret"));
}

#[test]
fn undefined_variables_are_a_usage_error() {
    let flow = from_value(json!({"steps": [{"tap": {"find": {"text": "${NOPE}"}}}]})).unwrap();
    let err = prepare_vars(&flow, &BTreeMap::new())
        .unwrap_err()
        .to_string();
    assert!(err.contains("NOPE") && err.contains("--var"), "{err}");
    let overrides = parse_var_overrides(&["NOPE=yes".into()]).unwrap();
    assert!(prepare_vars(&flow, &overrides).is_ok());
    assert!(parse_var_overrides(&["novalue".into()]).is_err());
    assert!(parse_var_overrides(&["1X=a".into()]).is_err());
}

#[test]
fn slugs_are_file_name_safe() {
    assert_eq!(runner::slug("after ***"), "after");
    assert_eq!(runner::slug("Home screen/1"), "Home-screen-1");
    assert_eq!(runner::slug("***"), "step");
}

/// `shots/<name>` the way `Path::join` writes it on this OS.
fn shot(name: &str) -> String {
    std::path::Path::new("shots")
        .join(name)
        .to_string_lossy()
        .into_owned()
}
