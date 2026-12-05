//! Keeps secrets out of session recordings: what was typed into a field that
//! looks like a password, values under secret-looking keys, `KEY=value` pairs
//! with a secret key (e.g. `--dart-define=API_TOKEN=…`) and token-like
//! strings are replaced before an event is written, and any value withheld
//! from the arguments is scrubbed from the result too.

use serde_json::{json, Map, Value};

pub const REDACTED: &str = "[redacted]";

/// Words that mark a field or key as holding a secret wherever they appear.
const SECRET_WORDS: &[&str] = &[
    "password",
    "passwd",
    "passcode",
    "passphrase",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "credential",
    "privatekey",
    "private_key",
    "mnemonic",
];

/// Short words that mark a secret only as a whole word (`pin`, not `spinner`).
const SECRET_TOKENS: &[&str] = &["pin", "pwd", "otp", "cvv", "cvc", "ssn", "auth", "iban"];

/// Does a field name, key, label or hint suggest it holds a secret?
pub fn looks_secret_name(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if SECRET_WORDS.iter().any(|w| lower.contains(w)) {
        return true;
    }
    words(s).iter().any(|w| SECRET_TOKENS.contains(&w.as_str()))
}

/// Split on non-alphanumerics and camelCase boundaries, lowercased.
fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        cur.extend(c.to_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Does a value itself look like a credential (a long opaque token or a
/// well-known key prefix)?
pub fn looks_secret_value(s: &str) -> bool {
    let t = s.trim();
    const PREFIXES: &[&str] = &[
        "sk-",
        "sk_",
        "ghp_",
        "gho_",
        "github_pat_",
        "xox",
        "AKIA",
        "eyJ",
    ];
    if PREFIXES.iter().any(|p| t.starts_with(p)) && t.len() >= 12 {
        return true;
    }
    // Long, opaque and not a path, address, email, git SHA or device UUID.
    t.len() >= 24
        && !t.contains(|c: char| c.is_whitespace() || matches!(c, '/' | '\\' | '@' | ':'))
        && t.chars().any(|c| c.is_ascii_digit())
        && t.chars().any(|c| c.is_ascii_alphabetic())
        && !t.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The arguments with secrets replaced, and the secret strings withheld (so
/// the result can be scrubbed of them too).
pub fn redact_args(tool: &str, args: &Value) -> (Value, Vec<String>) {
    let mut withheld = Vec::new();
    let mut redacted = redact(args, &mut withheld);
    if tool == "interact" || tool == "run_flow" {
        redact_typed_text(args, &mut redacted, &mut withheld);
    }
    (redacted, withheld)
}

/// Remove every withheld secret from the strings inside `v`.
pub fn scrub_value(v: Value, withheld: &[String]) -> Value {
    if withheld.iter().all(|w| w.len() < 3) {
        return v;
    }
    match v {
        Value::String(s) => Value::String(scrub(&s, withheld)),
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|i| scrub_value(i, withheld))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, val)| (k, scrub_value(val, withheld)))
                .collect(),
        ),
        other => other,
    }
}

fn scrub(text: &str, withheld: &[String]) -> String {
    withheld
        .iter()
        .filter(|w| w.len() >= 3)
        .fold(text.to_string(), |acc, w| acc.replace(w.as_str(), REDACTED))
}

/// Typing into a field whose finder looks secret: drop the text. Applies to
/// `interact` (`text` beside `find`) and to every `type` step of `run_flow`.
fn redact_typed_text(args: &Value, out: &mut Value, withheld: &mut Vec<String>) {
    if let Some(steps) = args["steps"].as_array() {
        for (i, step) in steps.iter().enumerate() {
            if step.get("type").is_some() {
                redact_typed_text(&step["type"], &mut out["steps"][i]["type"], withheld);
            }
        }
    }
    let Some(text) = args["text"].as_str() else {
        return;
    };
    let finder_secret = ["find", "within"].iter().any(|k| {
        args[*k]
            .as_object()
            .is_some_and(|f| f.values().filter_map(Value::as_str).any(looks_secret_name))
    });
    if finder_secret || looks_secret_value(text) {
        out["text"] = json!(REDACTED);
        if !text.is_empty() {
            withheld.push(text.to_string());
        }
    }
}

fn redact(v: &Value, withheld: &mut Vec<String>) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, val) in map {
                let secret_key = looks_secret_name(k) && !val.is_boolean() && !val.is_null();
                if secret_key {
                    collect_strings(val, withheld);
                    out.insert(k.clone(), json!(REDACTED));
                } else {
                    out.insert(k.clone(), redact(val, withheld));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(|i| redact(i, withheld)).collect()),
        Value::String(s) => Value::String(redact_string(s, withheld)),
        other => other.clone(),
    }
}

fn redact_string(s: &str, withheld: &mut Vec<String>) -> String {
    // `API_TOKEN=x` and `--dart-define=API_TOKEN=x`: withhold everything
    // after the first `=` whose left side names a secret.
    for (i, _) in s.match_indices('=') {
        let (key, value) = (&s[..i], &s[i + 1..]);
        if looks_secret_name(key) && !value.is_empty() {
            withheld.push(value.to_string());
            return format!("{key}={REDACTED}");
        }
    }
    if looks_secret_value(s) {
        withheld.push(s.to_string());
        return REDACTED.to_string();
    }
    s.to_string()
}

fn collect_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) if !s.is_empty() => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|i| collect_strings(i, out)),
        Value::Object(m) => m.values().for_each(|i| collect_strings(i, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_names_match_whole_words_and_long_hints() {
        for s in [
            "password_field",
            "PasswordInput",
            "Enter PIN",
            "apiToken",
            "otp",
        ] {
            assert!(looks_secret_name(s), "{s}");
        }
        for s in ["spinner", "Email", "login_button", "author", "Increment"] {
            assert!(!looks_secret_name(s), "{s}");
        }
    }

    #[test]
    fn typed_password_is_withheld_and_scrubbed_from_the_result() {
        let args = json!({"action": "type", "find": {"key": "password_field"}, "text": "hunter2!"});
        let (redacted, withheld) = redact_args("interact", &args);
        assert_eq!(redacted["text"], REDACTED);
        assert_eq!(redacted["find"]["key"], "password_field");
        let result = scrub_value(json!({"typed": "hunter2! ok"}), &withheld);
        assert_eq!(result["typed"], "[redacted] ok");
    }

    #[test]
    fn ordinary_typed_text_is_kept() {
        let args = json!({"action": "type", "find": {"label": "Email"}, "text": "a@b.co"});
        let (redacted, withheld) = redact_args("interact", &args);
        assert_eq!(redacted["text"], "a@b.co");
        assert!(withheld.is_empty());
    }

    #[test]
    fn run_flow_type_steps_into_secret_fields_are_withheld() {
        let args = json!({"steps": [
            {"type": {"find": {"key": "password"}, "text": "s3cret-pw"}},
            {"type": {"find": {"key": "email"}, "text": "a@b.co"}}
        ]});
        let (redacted, withheld) = redact_args("run_flow", &args);
        assert_eq!(redacted["steps"][0]["type"]["text"], REDACTED);
        assert_eq!(redacted["steps"][1]["type"]["text"], "a@b.co");
        assert_eq!(withheld, vec!["s3cret-pw".to_string()]);
    }

    #[test]
    fn secret_keys_defines_and_tokens_are_redacted() {
        let args = json!({
            "path": "app",
            "extra_args": ["--dart-define=API_TOKEN=abc123", "--dart-define=FLAVOR=dev"],
            "password": "pw",
            "note": "sk-live-1234567890abcdef",
        });
        let (redacted, withheld) = redact_args("run_app", &args);
        let text = redacted.to_string();
        assert!(
            !text.contains("abc123") && !text.contains("sk-live"),
            "{text}"
        );
        assert!(text.contains("FLAVOR=dev"));
        assert!(withheld.contains(&"abc123".to_string()));
    }
}
