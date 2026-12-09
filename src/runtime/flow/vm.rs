//! Run flow steps against one app over its VM Service, using the same
//! code as the `interact` tool (so ambiguous or covered targets are refused
//! the same way).

use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::near;
use super::runner::StepExecutor;
use super::spec::{AssertTextStep, DeepLinkStep, Step, Target};
use crate::runtime::connection::VmServiceClient;
use crate::runtime::interact::{self, Action, Finder};
use crate::runtime::tools::{capture_screenshot_file, collect_reload_report, ReloadMode};
use std::sync::Arc;

/// How many near matches a failed step lists.
const NEAR_MATCH_LIMIT: usize = 5;
/// How many on-screen elements are searched for near matches.
const NEAR_MATCH_SCAN: usize = 300;

/// The one app a run drives. To run a flow on several devices, make one
/// target (and one run) per device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowTarget {
    /// VM Service URI of a debug-mode app, e.g. from `flutter run`.
    pub uri: String,
    /// Project directory, for the `flutter screenshot` fallback.
    pub project: PathBuf,
    /// Device id, for the `flutter screenshot` fallback.
    pub device: Option<String>,
}

/// Opens the link of a `deeplink` step. It is blocking and supplied by
/// whoever owns the app session: the MCP server. `Err` means the app could
/// not be reached afterwards.
pub type LinkOpener = Arc<dyn Fn(&DeepLinkStep) -> Result<LinkOutcome> + Send + Sync>;

/// Where the app is after a `deeplink` step, and why the step failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkOutcome {
    /// The app's VM Service URI afterwards (a cold link restarts the app,
    /// so it changes).
    pub uri: String,
    /// Set when the link landed on another route than `expect_route`.
    pub failure: Option<String>,
}

pub struct VmExecutor {
    client: VmServiceClient,
    target: FlowTarget,
    opener: Option<LinkOpener>,
}

impl VmExecutor {
    /// Connect to the target app. An error here means the app could not be
    /// reached, not that a step failed.
    pub async fn connect(target: FlowTarget) -> Result<Self> {
        let client = VmServiceClient::connect(&target.uri)
            .await
            .with_context(|| format!("Cannot attach to the app at {}", target.uri))?;
        Ok(Self {
            client,
            target,
            opener: None,
        })
    }

    /// Let `deeplink` steps run, through `opener`.
    pub fn with_link_opener(mut self, opener: Option<LinkOpener>) -> Self {
        self.opener = opener;
        self
    }

    async fn deep_link(&mut self, step: &DeepLinkStep) -> Result<()> {
        let Some(opener) = self.opener.clone() else {
            bail!("`deeplink` steps need the MCP server's run_flow, which can restart and re-attach the app");
        };
        let step = step.clone();
        let outcome = tokio::task::spawn_blocking(move || opener(&step))
            .await
            .context("The deep link step stopped unexpectedly")??;
        // Follow the app to its new session before judging the step, so
        // the steps after a failed one still reach it.
        if outcome.uri != self.target.uri {
            self.client = VmServiceClient::connect(&outcome.uri)
                .await
                .context("Could not attach to the app after the deep link")?;
            self.target.uri = outcome.uri;
        }
        match outcome.failure {
            Some(failure) => bail!("{failure}"),
            None => Ok(()),
        }
    }

    async fn perform(&self, action: Action) -> Result<Value> {
        interact::perform(&self.client, &action, interact::ScreenDetail::Changes).await
    }

    /// The visible widgets matching `finder` right now.
    async fn visible_matches(&self, finder: &Finder) -> Result<Vec<Value>> {
        let check = Action::Wait {
            finder: finder.clone(),
            gone: false,
            timeout: Duration::ZERO,
        };
        match self.perform(check).await {
            Ok(v) => Ok(v["matches"].as_array().cloned().unwrap_or_default()),
            Err(e) if e.to_string().starts_with("Timed out") => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    async fn assert_visible(&self, t: &Target, want: bool) -> Result<()> {
        let matches = self.visible_matches(&t.find).await?;
        let what = describe(&t.find);
        match (want, matches.len()) {
            (true, 0) => bail!("Expected {what} to be visible, but no widget on screen matches it"),
            (true, n) if t.index.is_some_and(|i| i >= n) => bail!(
                "Expected match {} of {what} to be visible, but only {n} widget(s) match",
                t.index.unwrap_or_default()
            ),
            (false, n) if n > 0 => bail!(
                "Expected {what} not to be visible, but {n} widget(s) on screen match: {}",
                labels(&matches)
            ),
            _ => Ok(()),
        }
    }

    async fn assert_text(&self, a: &AssertTextStep) -> Result<()> {
        let matches = self.visible_matches(&a.find).await?;
        let what = describe(&a.find);
        let chosen = match (a.index, matches.len()) {
            (_, 0) => bail!("No widget on screen matches {what}"),
            (Some(i), n) if i >= n => {
                bail!("index {i} is out of range: {n} widget(s) match {what}")
            }
            (Some(i), _) => &matches[i],
            (None, 1) => &matches[0],
            (None, n) => bail!(
                "{n} widgets match {what}; pass `index` to pick one: {}",
                labels(&matches)
            ),
        };
        let actual = chosen["label"].as_str().unwrap_or_default();
        let (ok, expectation) = match (&a.equals, &a.contains) {
            (Some(want), _) => (actual == want, format!("to equal {want:?}")),
            (None, Some(want)) => (
                actual.contains(want.as_str()),
                format!("to contain {want:?}"),
            ),
            (None, None) => bail!("`assert_text` needs `equals` or `contains`"),
        };
        if !ok {
            bail!("Expected the text of {what} {expectation}, but it is {actual:?}");
        }
        Ok(())
    }

    async fn reload(&mut self, full_restart: bool) -> Result<()> {
        let mode = if full_restart {
            ReloadMode::HotRestart
        } else {
            ReloadMode::HotReload
        };
        let report = collect_reload_report(&self.client, &self.target.uri, mode).await?;
        if !report.success {
            bail!(
                "{} failed (via {}): {}",
                if full_restart {
                    "Hot restart"
                } else {
                    "Hot reload"
                },
                report.via,
                report.reason.as_deref().unwrap_or("no reason given")
            );
        }
        if full_restart {
            // A restart starts a new isolate; attach to it.
            tokio::time::sleep(Duration::from_millis(1500)).await;
            self.client = VmServiceClient::connect(&self.target.uri)
                .await
                .context("Could not re-attach to the app after the hot restart")?;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        Ok(())
    }
}

impl StepExecutor for VmExecutor {
    async fn run(&mut self, step: &Step) -> Result<()> {
        let action = match step {
            Step::Tap(t) => Action::Tap {
                finder: t.find.clone(),
                index: t.index,
            },
            Step::LongPress(t) => Action::LongPress {
                finder: t.find.clone(),
                index: t.index,
            },
            Step::Type(t) => Action::Type {
                finder: t.find.clone(),
                index: t.index,
                text: t.text.clone(),
                submit: t.submit,
            },
            Step::Scroll(s) => match &s.find {
                Some(f) => Action::ScrollTo {
                    finder: f.clone(),
                    index: s.index,
                },
                None => Action::ScrollBy {
                    within: s.within.clone().filter(|f| !f.is_empty()),
                    dx: s.dx,
                    dy: s.dy,
                },
            },
            Step::Back {} => Action::Back,
            Step::WaitFor(w) => Action::Wait {
                finder: w.find.clone(),
                gone: w.gone,
                timeout: Duration::from_millis(w.timeout_ms),
            },
            Step::AssertVisible(t) => return self.assert_visible(t, true).await,
            Step::AssertNotVisible(t) => return self.assert_visible(t, false).await,
            Step::AssertText(a) => return self.assert_text(a).await,
            Step::Reload(r) => return self.reload(r.full_restart).await,
            Step::Deeplink(d) => return self.deep_link(d).await,
            Step::Screenshot(_) => bail!("screenshot steps are taken by the runner"),
        };
        self.perform(action).await.map(|_| ())
    }

    async fn screenshot(&mut self, path: &Path) -> Result<()> {
        capture_screenshot_file(
            &self.client,
            path,
            &self.target.project,
            self.target.device.as_deref(),
        )
        .await
        .map(|_| ())
    }

    async fn near_matches(&mut self, finder: &Finder) -> Result<Vec<Value>> {
        let screen = interact::describe(&self.client, NEAR_MATCH_SCAN).await?;
        let elements = screen["elements"].as_array().cloned().unwrap_or_default();
        Ok(near::rank(finder, &elements, NEAR_MATCH_LIMIT))
    }
}

fn describe(finder: &Finder) -> String {
    serde_json::to_string(finder).unwrap_or_default()
}

/// `"Text: OK", "Text: Cancel"` for an error message.
fn labels(matches: &[Value]) -> String {
    matches
        .iter()
        .take(10)
        .map(|m| {
            format!(
                "{}: {:?}",
                m["type"].as_str().unwrap_or("?"),
                m["label"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}
