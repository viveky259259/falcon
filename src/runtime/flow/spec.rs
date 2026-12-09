//! The flow file format: a name, optional variables and a list of steps.
//!
//! Flows are read from YAML or JSON. Both go through `serde_json::Value`
//! first, so the two formats accept exactly the same shapes:
//!
//! ```yaml
//! name: login
//! vars:
//!   EMAIL: demo@example.com
//!   PASSWORD: { env: DEMO_PASSWORD, secret: true }
//! steps:
//!   - tap: { find: { text: Sign in } }
//!   - type: { find: { key: email }, text: "${EMAIL}" }
//!   - type: { find: { key: password }, text: "${PASSWORD}", submit: true }
//!   - wait_for: { find: { text: Welcome }, timeout_ms: 8000 }
//!   - assert_text: { find: { key: greeting }, contains: "${EMAIL}" }
//!   - screenshot: home
//!   - back
//! ```
//!
//! Selectors are the `find` object the `interact` tool takes (`text`,
//! `text_contains`, `key`, `type`, `tooltip`, `label`), plus `index` to pick
//! one of several matches.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

use super::vars::references;
use crate::runtime::interact::Finder;

/// Longest a single `wait_for` may wait.
pub const MAX_TIMEOUT_MS: u64 = 120_000;

/// A parsed flow.
#[derive(Debug, Clone, PartialEq)]
pub struct Flow {
    pub name: String,
    pub description: Option<String>,
    pub vars: BTreeMap<String, VarSpec>,
    pub continue_on_failure: bool,
    pub steps: Vec<FlowStep>,
}

/// One step and the optional name it is reported under.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowStep {
    pub name: Option<String>,
    pub step: Step,
}

/// A variable: a plain value, or a value read from the environment and/or
/// marked secret so it never appears in output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VarSpec {
    Value(String),
    Spec(VarDef),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VarDef {
    /// The value, or the default when `env` is unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Environment variable to read the value from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    /// Replace the value with `***` everywhere in the output.
    #[serde(default)]
    pub secret: bool,
}

impl VarSpec {
    pub fn is_secret(&self) -> bool {
        matches!(self, VarSpec::Spec(d) if d.secret)
    }
}

/// A widget to act on: the `interact` finder plus which match to use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub find: Finder,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeStep {
    pub find: Finder,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    pub text: String,
    #[serde(default)]
    pub submit: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScrollStep {
    /// Scroll this widget into view (searching lazy lists page by page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub find: Option<Finder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// Or scroll by this many logical pixels.
    #[serde(default)]
    pub dx: f64,
    #[serde(default)]
    pub dy: f64,
    /// With `dx`/`dy`: the scrollable inside this widget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Finder>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitStep {
    pub find: Finder,
    /// Wait for the widget to disappear instead.
    #[serde(default)]
    pub gone: bool,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

fn default_timeout_ms() -> u64 {
    5_000
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssertTextStep {
    pub find: Finder,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contains: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotStep {
    /// File name stem for the PNG; defaults to `step`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReloadStep {
    /// Hot restart (new isolate, app state reset) instead of hot reload.
    #[serde(default)]
    pub full_restart: bool,
}

/// Open a deep link in the app (see the `deep_link` MCP tool). Needs the
/// MCP server's `run_flow`, which owns the app session a cold link restarts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeepLinkStep {
    pub uri: String,
    /// Stop the app first so the link cold-starts it.
    #[serde(default)]
    pub cold: bool,
    /// The route the link must land on; a different route fails the step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_route: Option<String>,
    #[serde(default = "default_link_timeout_ms")]
    pub timeout_ms: u64,
}

fn default_link_timeout_ms() -> u64 {
    10_000
}

/// One thing a flow does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Tap(Target),
    LongPress(Target),
    Type(TypeStep),
    Scroll(ScrollStep),
    Back {},
    WaitFor(WaitStep),
    AssertVisible(Target),
    AssertNotVisible(Target),
    AssertText(AssertTextStep),
    Screenshot(ScreenshotStep),
    Reload(ReloadStep),
    Deeplink(DeepLinkStep),
}

/// Every step keyword, in the order the docs list them.
pub const STEP_KINDS: &[&str] = &[
    "tap",
    "long_press",
    "type",
    "scroll",
    "back",
    "wait_for",
    "assert_visible",
    "assert_not_visible",
    "assert_text",
    "screenshot",
    "reload",
    "deeplink",
];

impl Step {
    pub fn kind(&self) -> &'static str {
        match self {
            Step::Tap(_) => "tap",
            Step::LongPress(_) => "long_press",
            Step::Type(_) => "type",
            Step::Scroll(_) => "scroll",
            Step::Back {} => "back",
            Step::WaitFor(_) => "wait_for",
            Step::AssertVisible(_) => "assert_visible",
            Step::AssertNotVisible(_) => "assert_not_visible",
            Step::AssertText(_) => "assert_text",
            Step::Screenshot(_) => "screenshot",
            Step::Reload(_) => "reload",
            Step::Deeplink(_) => "deeplink",
        }
    }

    /// The selector the step looks for, if any. Used to list near matches
    /// when the step fails.
    pub fn finder(&self) -> Option<&Finder> {
        match self {
            Step::Tap(t) | Step::LongPress(t) | Step::AssertVisible(t) => Some(&t.find),
            Step::AssertNotVisible(_) => None,
            Step::Type(t) => Some(&t.find),
            Step::Scroll(s) => s.find.as_ref(),
            Step::WaitFor(w) if !w.gone => Some(&w.find),
            Step::AssertText(a) => Some(&a.find),
            _ => None,
        }
    }

    /// The step's arguments as compact JSON, e.g. `{"find":{"text":"OK"}}`.
    pub fn args_json(&self) -> String {
        match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map
                .into_iter()
                .next()
                .map(|(_, v)| v.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// Apply `f` to every string in the step (finder fields, typed text,
    /// expected text, screenshot names).
    pub fn map_strings(&self, f: &dyn Fn(&str) -> Result<String>) -> Result<Step> {
        let mut value = serde_json::to_value(self)?;
        map_value_strings(&mut value, f)?;
        Ok(serde_json::from_value(value)?)
    }

    fn validate(&self) -> Result<()> {
        let need = |f: &Finder| -> Result<()> {
            if f.is_empty() {
                bail!("`find` needs at least one field (text, text_contains, key, type, tooltip or label)");
            }
            Ok(())
        };
        match self {
            Step::Tap(t) | Step::LongPress(t) | Step::AssertVisible(t) => need(&t.find),
            Step::AssertNotVisible(t) => need(&t.find),
            Step::Type(t) => need(&t.find),
            Step::Scroll(s) => match &s.find {
                Some(f) => need(f),
                None if s.dx != 0.0 || s.dy != 0.0 => Ok(()),
                None => bail!("`scroll` needs `find` (scroll it into view) or `dx`/`dy`"),
            },
            Step::WaitFor(w) => {
                need(&w.find)?;
                if w.timeout_ms > MAX_TIMEOUT_MS {
                    bail!("`timeout_ms` is at most {MAX_TIMEOUT_MS}");
                }
                Ok(())
            }
            Step::AssertText(a) => {
                need(&a.find)?;
                match (&a.equals, &a.contains) {
                    (Some(_), None) | (None, Some(_)) => Ok(()),
                    _ => bail!("`assert_text` needs exactly one of `equals` or `contains`"),
                }
            }
            Step::Deeplink(d) => {
                if !d.uri.contains(':') {
                    bail!("`uri` must be a link such as myapp://path");
                }
                if d.timeout_ms > MAX_TIMEOUT_MS {
                    bail!("`timeout_ms` is at most {MAX_TIMEOUT_MS}");
                }
                Ok(())
            }
            Step::Back {} | Step::Screenshot(_) | Step::Reload(_) => Ok(()),
        }
    }
}

fn map_value_strings(value: &mut Value, f: &dyn Fn(&str) -> Result<String>) -> Result<()> {
    match value {
        Value::String(s) => *s = f(s)?,
        Value::Array(items) => {
            for item in items {
                map_value_strings(item, f)?;
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                map_value_strings(item, f)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Which syntax a flow file is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Yaml,
    Json,
}

impl Format {
    /// `.json` files are JSON; everything else is read as YAML.
    pub fn from_path(path: &std::path::Path) -> Format {
        match path.extension().and_then(|e| e.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("json") => Format::Json,
            _ => Format::Yaml,
        }
    }
}

/// Parse a flow from text.
pub fn parse(text: &str, format: Format) -> Result<Flow> {
    let value: Value = match format {
        Format::Json => serde_json::from_str(text).context("Invalid JSON")?,
        Format::Yaml => serde_yaml::from_str(text).context("Invalid YAML")?,
    };
    from_value(value)
}

/// Read and parse a flow file.
pub fn load(path: &std::path::Path) -> Result<Flow> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("Cannot read flow file {}", path.display()))?;
    parse(&text, Format::from_path(path))
        .with_context(|| format!("Invalid flow file {}", path.display()))
}

/// Build a flow from an already-decoded value (e.g. an MCP argument).
pub fn from_value(value: Value) -> Result<Flow> {
    let Value::Object(mut map) = value else {
        bail!("A flow is an object with `name` and `steps`");
    };
    let name = match map.remove("name") {
        Some(Value::String(s)) if !s.trim().is_empty() => s,
        None => "flow".to_string(),
        Some(_) => bail!("`name` must be a non-empty string"),
    };
    let description = match map.remove("description") {
        Some(Value::String(s)) => Some(s),
        None => None,
        Some(_) => bail!("`description` must be a string"),
    };
    let continue_on_failure = match map.remove("continue_on_failure") {
        Some(Value::Bool(b)) => b,
        None => false,
        Some(_) => bail!("`continue_on_failure` must be true or false"),
    };
    let vars = parse_vars(map.remove("vars").or_else(|| map.remove("variables")))?;
    let steps = match map.remove("steps") {
        Some(Value::Array(steps)) => steps,
        _ => bail!("A flow needs `steps`: a list of steps"),
    };
    if let Some(key) = map.keys().next() {
        bail!("Unknown flow field `{key}` (expected name, description, vars, continue_on_failure, steps)");
    }
    let steps = steps
        .into_iter()
        .enumerate()
        .map(|(i, raw)| parse_step(raw).with_context(|| format!("step {}", i + 1)))
        .collect::<Result<Vec<_>>>()?;
    if steps.is_empty() {
        bail!("A flow needs at least one step");
    }
    let flow = Flow {
        name,
        description,
        vars,
        continue_on_failure,
        steps,
    };
    Ok(flow)
}

/// Variables, with YAML scalars like `PIN: 1234` read as strings.
pub fn parse_vars(value: Option<Value>) -> Result<BTreeMap<String, VarSpec>> {
    let map = match value {
        None | Some(Value::Null) => return Ok(BTreeMap::new()),
        Some(Value::Object(map)) => map,
        Some(_) => bail!("`vars` must be a map of NAME: value"),
    };
    let mut vars = BTreeMap::new();
    for (name, raw) in map {
        if !is_var_name(&name) {
            bail!("Invalid variable name `{name}` (use letters, digits and _)");
        }
        let raw = match raw {
            Value::Number(n) => Value::String(n.to_string()),
            Value::Bool(b) => Value::String(b.to_string()),
            other => other,
        };
        let spec: VarSpec = serde_json::from_value(raw).map_err(|_| {
            anyhow::anyhow!(
                "Variable `{name}` must be a string or {{ value, env, secret }} (no other fields)"
            )
        })?;
        vars.insert(name, spec);
    }
    Ok(vars)
}

pub fn is_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// One step: `back`, `{ tap: {...} }` or `{ name: ..., tap: {...} }`.
fn parse_step(raw: Value) -> Result<FlowStep> {
    let mut map = match raw {
        Value::String(kind) => Map::from_iter([(kind, Value::Object(Map::new()))]),
        Value::Object(map) => map,
        _ => bail!("A step is a keyword like `back` or a map like `tap: {{ find: ... }}`"),
    };
    let name = match map.remove("name") {
        Some(Value::String(s)) => Some(s),
        None => None,
        Some(_) => bail!("`name` must be a string"),
    };
    if map.len() != 1 {
        let keys: Vec<&String> = map.keys().collect();
        bail!(
            "A step needs exactly one action ({}), found {:?}",
            STEP_KINDS.join(", "),
            keys
        );
    }
    let (kind, args) = map.into_iter().next().unwrap_or_default();
    if !STEP_KINDS.contains(&kind.as_str()) {
        bail!(
            "Unknown step `{kind}`: use one of {}",
            STEP_KINDS.join(", ")
        );
    }
    let args = match (kind.as_str(), args) {
        (_, Value::Null) => Value::Object(Map::new()),
        ("screenshot", Value::String(name)) => serde_json::json!({ "name": name }),
        (_, other) => other,
    };
    let step: Step = serde_json::from_value(Value::Object(Map::from_iter([(kind.clone(), args)])))
        .map_err(|e| anyhow::anyhow!("`{kind}`: {e}"))?;
    step.validate().with_context(|| format!("`{kind}`"))?;
    Ok(FlowStep { name, step })
}

impl Flow {
    /// Every `${VAR}` the steps use that no variable defines, given the
    /// names that will be defined at run time.
    pub fn undefined_vars(&self, defined: &dyn Fn(&str) -> bool) -> Vec<String> {
        let mut missing = Vec::new();
        for s in &self.steps {
            let found = std::cell::RefCell::new(Vec::new());
            let _ = s.step.map_strings(&|text| {
                found.borrow_mut().extend(references(text));
                Ok(text.to_string())
            });
            for name in found.into_inner() {
                if !defined(&name) && !missing.contains(&name) {
                    missing.push(name);
                }
            }
        }
        missing
    }
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
