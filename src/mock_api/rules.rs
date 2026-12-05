//! Mock rules: which requests to answer, and with what.
//!
//! A rule matches on method, path pattern, and optionally host and query
//! parameters. When several rules match, the one added last wins, so adding a
//! rule overrides an earlier one for the same route.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Longest delay a rule may ask for.
pub const MAX_DELAY_MS: u64 = 60_000;
/// Largest `body_file` served.
const MAX_BODY_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// One mocked route and its canned response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MockRule {
    /// Name used by `list`, `observed` and to replace the rule later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// HTTP method, or `*` for any.
    #[serde(default = "any_method")]
    pub method: String,
    /// Path pattern: `/orders`, `/orders/*` (`*` or `:id` is one segment),
    /// `/api/**` (any rest).
    pub path: String,
    /// Host to match, e.g. `api.example.com` or `*.example.com`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Query parameters that must be present; the value `*` means any value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub query: BTreeMap<String, String>,
    #[serde(default = "ok_status")]
    pub status: u16,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// JSON body, sent as `application/json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<serde_json::Value>,
    /// Raw text body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_text: Option<String>,
    /// File whose bytes are the body; relative paths resolve against the
    /// rules file's directory (CLI) or the project directory (MCP).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_file: Option<PathBuf>,
    /// Wait this long before answering.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub delay_ms: u64,
}

fn any_method() -> String {
    "*".to_string()
}

fn ok_status() -> u16 {
    200
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

/// A rules file: a list of rules, or `{ rules: [...] }`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RulesFile {
    List(Vec<MockRule>),
    Wrapped { rules: Vec<MockRule> },
}

/// Load rules from a YAML or JSON file (JSON is valid YAML).
pub fn load_rules_file(path: &Path) -> Result<Vec<MockRule>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("Cannot read rules file {}", path.display()))?;
    let parsed: RulesFile = serde_yaml::from_str(&text)
        .with_context(|| format!("Invalid rules file {}", path.display()))?;
    Ok(match parsed {
        RulesFile::List(rules) | RulesFile::Wrapped { rules } => rules,
    })
}

/// What a rule is matched against.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RequestInfo {
    pub method: String,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub path: String,
    pub query: Option<String>,
}

impl MockRule {
    /// Reject rules that could never match or would write a broken response.
    pub fn validate(&self, base_dir: &Path) -> Result<()> {
        if !self.path.starts_with('/') {
            bail!("rule path `{}` must start with `/`", self.path);
        }
        let segments: Vec<&str> = self.path.split('/').collect();
        if let Some(i) = segments.iter().position(|s| *s == "**") {
            if i != segments.len() - 1 {
                bail!("`**` may only end a path pattern: `{}`", self.path);
            }
        }
        if self.method != "*" && !is_token(&self.method) {
            bail!("invalid method `{}`", self.method);
        }
        if !(100..=999).contains(&self.status) {
            bail!("status {} is not a valid HTTP status", self.status);
        }
        let bodies = [
            self.body.is_some(),
            self.body_text.is_some(),
            self.body_file.is_some(),
        ];
        if bodies.iter().filter(|b| **b).count() > 1 {
            bail!("give at most one of `body`, `body_text` and `body_file`");
        }
        if self.delay_ms > MAX_DELAY_MS {
            bail!("delay_ms {} exceeds {MAX_DELAY_MS}", self.delay_ms);
        }
        for (name, value) in &self.headers {
            if !is_token(name) {
                bail!("invalid header name `{name}`");
            }
            if value.contains(['\r', '\n']) {
                bail!("header `{name}` must not contain line breaks");
            }
            if is_framing_header(name) {
                bail!("header `{name}` is set by the mock server and cannot be overridden");
            }
        }
        if let Some(id) = &self.id {
            if id.trim().is_empty() {
                bail!("rule id must not be empty");
            }
        }
        if let Some(file) = &self.body_file {
            let resolved = resolve(base_dir, file);
            let meta = std::fs::metadata(&resolved)
                .with_context(|| format!("body_file {} not found", resolved.display()))?;
            if !meta.is_file() || meta.len() > MAX_BODY_FILE_BYTES {
                bail!(
                    "body_file {} must be a file of at most 50 MB",
                    resolved.display()
                );
            }
        }
        Ok(())
    }

    /// Whether this rule answers `req`.
    pub fn matches(&self, req: &RequestInfo) -> bool {
        (self.method == "*" || self.method.eq_ignore_ascii_case(&req.method))
            && path_matches(&self.path, &req.path)
            && self.host_matches(req)
            && query_matches(&self.query, req.query.as_deref())
    }

    fn host_matches(&self, req: &RequestInfo) -> bool {
        let Some(want) = self.host.as_deref() else {
            return true;
        };
        let Some(host) = req.host.as_deref() else {
            return false;
        };
        let (want_host, want_port) = match want.rsplit_once(':') {
            Some((h, p)) if p.parse::<u16>().is_ok() => (h, p.parse::<u16>().ok()),
            _ => (want, None),
        };
        if want_port.is_some() && want_port != req.port {
            return false;
        }
        match want_host.strip_prefix("*.") {
            Some(suffix) => {
                let host = host.to_ascii_lowercase();
                let suffix = suffix.to_ascii_lowercase();
                host.ends_with(&format!(".{suffix}"))
            }
            None => want_host.eq_ignore_ascii_case(host),
        }
    }

    /// A one-line description, e.g. `GET /orders -> 200`.
    pub fn summary(&self) -> String {
        let host = self.host.as_deref().unwrap_or("");
        format!("{} {}{} -> {}", self.method, host, self.path, self.status)
    }
}

/// Resolve `file` against `base_dir` unless it is absolute.
pub fn resolve(base_dir: &Path, file: &Path) -> PathBuf {
    if file.is_absolute() {
        file.to_path_buf()
    } else {
        base_dir.join(file)
    }
}

/// Headers the server writes itself; a rule setting them would corrupt framing.
fn is_framing_header(name: &str) -> bool {
    ["content-length", "transfer-encoding", "connection"]
        .iter()
        .any(|h| h.eq_ignore_ascii_case(name))
}

/// An HTTP token (RFC 9110): method and header-name characters.
pub fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn path_matches(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = trim_slash(pattern).split('/').collect();
    let got: Vec<&str> = trim_slash(path).split('/').collect();
    for (i, p) in pat.iter().enumerate() {
        if *p == "**" {
            return true;
        }
        let Some(g) = got.get(i) else {
            return false;
        };
        let wildcard = *p == "*" || p.starts_with(':') || (p.starts_with('{') && p.ends_with('}'));
        if wildcard {
            if g.is_empty() {
                return false;
            }
        } else if p != g {
            return false;
        }
    }
    pat.len() == got.len()
}

fn trim_slash(p: &str) -> &str {
    if p.len() > 1 {
        p.trim_end_matches('/')
    } else {
        p
    }
}

fn query_matches(want: &BTreeMap<String, String>, query: Option<&str>) -> bool {
    if want.is_empty() {
        return true;
    }
    let pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.unwrap_or("").as_bytes())
        .into_owned()
        .collect();
    want.iter().all(|(k, v)| {
        pairs
            .iter()
            .any(|(pk, pv)| pk == k && (v == "*" || pv == v))
    })
}

/// The active rules, newest last.
#[derive(Debug, Default)]
pub struct RuleSet {
    rules: Vec<MockRule>,
    next_id: u64,
}

impl RuleSet {
    /// Validate and add `rule`, replacing a rule with the same id. Returns its id.
    pub fn add(&mut self, mut rule: MockRule, base_dir: &Path) -> Result<String> {
        rule.validate(base_dir)?;
        let id = match &rule.id {
            Some(id) => id.clone(),
            None => loop {
                self.next_id += 1;
                let id = format!("rule-{}", self.next_id);
                if !self.rules.iter().any(|r| r.id.as_deref() == Some(&id)) {
                    break id;
                }
            },
        };
        rule.id = Some(id.clone());
        self.rules.retain(|r| r.id.as_deref() != Some(&id));
        self.rules.push(rule);
        Ok(id)
    }

    /// Replace every rule; nothing changes if any rule is invalid.
    pub fn replace_all(&mut self, rules: Vec<MockRule>, base_dir: &Path) -> Result<()> {
        let mut fresh = RuleSet::default();
        for (i, rule) in rules.into_iter().enumerate() {
            fresh
                .add(rule, base_dir)
                .with_context(|| format!("rule {}", i + 1))?;
        }
        *self = fresh;
        Ok(())
    }

    /// The rule that answers `req`: the last one added that matches.
    pub fn find(&self, req: &RequestInfo) -> Option<&MockRule> {
        self.rules.iter().rev().find(|r| r.matches(req))
    }

    pub fn rules(&self) -> &[MockRule] {
        &self.rules
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
