//! `${VAR}` substitution and secret masking.
//!
//! A variable marked `secret` is substituted into the steps sent to the app,
//! but every string the run reports (step names, errors, near matches) shows
//! `***` in its place: step names are rendered from the unsubstituted step
//! with secrets masked, and every other reported string has secret values
//! replaced wherever they occur.

use anyhow::{bail, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use super::spec::{is_var_name, VarSpec};

/// What a secret is shown as.
pub const MASK: &str = "***";

/// Resolved variable values, and which of them are secret.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vars {
    values: BTreeMap<String, String>,
    secrets: BTreeSet<String>,
}

impl Vars {
    /// Resolve the flow's variables. For each one: an override (e.g. from
    /// `--var NAME=value`) wins, then its `env` variable when set, then its
    /// `value`. Overrides may also add variables the flow does not declare.
    /// A variable declared secret stays secret whatever its value's source.
    pub fn resolve(
        declared: &BTreeMap<String, VarSpec>,
        overrides: &BTreeMap<String, String>,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Vars> {
        let mut vars = Vars::default();
        for (name, spec) in declared {
            let value =
                match (overrides.get(name), spec) {
                    (Some(v), _) => v.clone(),
                    (None, VarSpec::Value(v)) => v.clone(),
                    (None, VarSpec::Spec(def)) => {
                        match (def.env.as_deref().and_then(env), &def.value) {
                        (Some(v), _) => v,
                        (None, Some(v)) => v.clone(),
                        (None, None) => match &def.env {
                            Some(e) => bail!(
                                "Variable `{name}` has no value: set the environment variable {e} or pass --var {name}=..."
                            ),
                            None => bail!("Variable `{name}` has no `value` or `env`"),
                        },
                    }
                    }
                };
            if spec.is_secret() {
                vars.secrets.insert(name.clone());
            }
            vars.values.insert(name.clone(), value);
        }
        for (name, value) in overrides {
            if !is_var_name(name) {
                bail!("Invalid variable name `{name}` (use letters, digits and _)");
            }
            vars.values
                .entry(name.clone())
                .or_insert_with(|| value.clone());
        }
        Ok(vars)
    }

    pub fn is_defined(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// `s` with every `${NAME}` replaced by its value; `$${` is a literal
    /// `${`. An undefined variable is an error.
    pub fn substitute(&self, s: &str) -> Result<String> {
        expand(s, &mut |name| self.values.get(name).cloned())
    }

    /// `s` with variables substituted for display: secrets become `***`,
    /// undefined variables stay as written.
    pub fn display(&self, s: &str) -> String {
        expand(s, &mut |name| {
            if self.secrets.contains(name) {
                Some(MASK.to_string())
            } else {
                Some(
                    self.values
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| format!("${{{name}}}")),
                )
            }
        })
        .unwrap_or_else(|_| s.to_string())
    }

    /// `s` with every occurrence of a secret value replaced by `***`.
    pub fn mask(&self, s: &str) -> String {
        let mut secrets: Vec<String> = Vec::new();
        for value in self
            .secrets
            .iter()
            .filter_map(|name| self.values.get(name))
            .filter(|v| !v.is_empty())
        {
            secrets.push(value.clone());
            // Errors quote finders as JSON, which escapes `"` and `\`.
            let quoted = serde_json::to_string(value).unwrap_or_default();
            let escaped = quoted.trim_matches('"');
            if escaped != value {
                secrets.push(escaped.to_string());
            }
        }
        // Longest first, so a secret containing another is masked whole.
        secrets.sort_by_key(|v| std::cmp::Reverse(v.len()));
        let mut out = s.to_string();
        for secret in secrets {
            out = out.replace(secret.as_str(), MASK);
        }
        out
    }

    /// Mask every string inside a JSON value.
    pub fn mask_value(&self, value: &mut Value) {
        match value {
            Value::String(s) => *s = self.mask(s),
            Value::Array(items) => items.iter_mut().for_each(|v| self.mask_value(v)),
            Value::Object(map) => map.values_mut().for_each(|v| self.mask_value(v)),
            _ => {}
        }
    }
}

/// The variable names `s` refers to, in order.
pub fn references(s: &str) -> Vec<String> {
    let mut found = Vec::new();
    let _ = expand(s, &mut |name| {
        found.push(name.to_string());
        Some(String::new())
    });
    found
}

/// Replace each `${NAME}` with `lookup(NAME)`, failing when it returns
/// `None`. `$${` is a literal `${`; anything else is copied as is.
fn expand(s: &str, lookup: &mut dyn FnMut(&str) -> Option<String>) -> Result<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('$') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(after) = tail.strip_prefix("$${") {
            out.push_str("${");
            rest = after;
            continue;
        }
        if let Some(body) = tail.strip_prefix("${") {
            if let Some(end) = body.find('}') {
                let name = &body[..end];
                if is_var_name(name) {
                    match lookup(name) {
                        Some(v) => out.push_str(&v),
                        None => bail!("Undefined variable `${{{name}}}`"),
                    }
                    rest = &body[end + 1..];
                    continue;
                }
            }
        }
        out.push('$');
        rest = &tail[1..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::flow::spec::VarDef;

    fn declared() -> BTreeMap<String, VarSpec> {
        BTreeMap::from([
            (
                "EMAIL".to_string(),
                VarSpec::Value("demo@example.com".into()),
            ),
            (
                "PASSWORD".to_string(),
                VarSpec::Spec(VarDef {
                    value: Some("default-pw".into()),
                    env: Some("FLOW_PW".into()),
                    secret: true,
                }),
            ),
        ])
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn substitutes_and_escapes() {
        let vars = Vars::resolve(&declared(), &BTreeMap::new(), &no_env).unwrap();
        assert_eq!(
            vars.substitute("hi ${EMAIL}, $5 and $${EMAIL} ${not a var}")
                .unwrap(),
            "hi demo@example.com, $5 and ${EMAIL} ${not a var}"
        );
        let err = vars.substitute("${MISSING}").unwrap_err().to_string();
        assert!(err.contains("Undefined variable `${MISSING}`"), "{err}");
        assert_eq!(references("${A} ${B} $${C}"), vec!["A", "B"]);
    }

    #[test]
    fn override_beats_env_beats_value() {
        let env = |name: &str| (name == "FLOW_PW").then(|| "from-env".to_string());
        let vars = Vars::resolve(&declared(), &BTreeMap::new(), &env).unwrap();
        assert_eq!(vars.substitute("${PASSWORD}").unwrap(), "from-env");
        let overrides = BTreeMap::from([
            ("PASSWORD".to_string(), "from-cli".to_string()),
            ("EXTRA".to_string(), "x".to_string()),
        ]);
        let vars = Vars::resolve(&declared(), &overrides, &env).unwrap();
        assert_eq!(vars.substitute("${PASSWORD}${EXTRA}").unwrap(), "from-clix");
        // An override keeps a declared secret secret.
        assert_eq!(vars.mask("pw=from-cli"), "pw=***");
    }

    #[test]
    fn missing_env_without_default_says_how_to_set_it() {
        let declared = BTreeMap::from([(
            "TOKEN".to_string(),
            VarSpec::Spec(VarDef {
                value: None,
                env: Some("API_TOKEN".into()),
                secret: true,
            }),
        )]);
        let err = Vars::resolve(&declared, &BTreeMap::new(), &no_env)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("API_TOKEN") && err.contains("--var TOKEN="),
            "{err}"
        );
    }

    #[test]
    fn secrets_never_show() {
        let vars = Vars::resolve(&declared(), &BTreeMap::new(), &no_env).unwrap();
        assert_eq!(
            vars.display("type ${EMAIL} / ${PASSWORD} / ${UNSET}"),
            "type demo@example.com / *** / ${UNSET}"
        );
        assert_eq!(
            vars.mask("No widget matches {\"text\":\"default-pw\"}"),
            "No widget matches {\"text\":\"***\"}"
        );
        let mut value = serde_json::json!({"a": ["default-pw!", {"b": "ok"}], "n": 1});
        vars.mask_value(&mut value);
        assert_eq!(
            value,
            serde_json::json!({"a": ["***!", {"b": "ok"}], "n": 1})
        );
        // Plain variables are not masked.
        assert_eq!(vars.mask("demo@example.com"), "demo@example.com");
    }

    #[test]
    fn json_escaped_secrets_are_masked_too() {
        let overrides = BTreeMap::from([("PASSWORD".to_string(), "a\"b".to_string())]);
        let vars = Vars::resolve(&declared(), &overrides, &no_env).unwrap();
        let quoted = serde_json::to_string(&serde_json::json!({"text": "a\"b"})).unwrap();
        assert_eq!(vars.mask(&quoted), r#"{"text":"***"}"#);
    }

    #[test]
    fn empty_secret_masks_nothing() {
        let overrides = BTreeMap::from([("PASSWORD".to_string(), String::new())]);
        let vars = Vars::resolve(&declared(), &overrides, &no_env).unwrap();
        assert_eq!(vars.mask("abc"), "abc");
    }
}
