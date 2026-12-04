//! Redaction for the session log: an argument summary that never carries
//! what was typed into a field that looks like a password or secret, plus
//! the string helpers (truncate, shorten, scrub) the other session modules
//! share. Tool-specific facts live in `session_details`.

use serde_json::{json, Map, Value};

/// Longest argument summary kept per step.
pub const MAX_ARGS_CHARS: usize = 300;
/// Longest result summary kept per step.
pub const MAX_SUMMARY_CHARS: usize = 400;
/// Longest single string kept inside an argument summary.
pub(super) const MAX_ARG_STRING: usize = 80;
/// Longest single string kept inside `details`.
pub(super) const MAX_DETAIL_STRING: usize = 300;
/// Most list items kept inside `details` and argument summaries.
pub(super) const MAX_ITEMS: usize = 20;
const REDACTED: &str = "[redacted]";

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

/// Cut `s` to at most `max` characters, marking the cut.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The redacted argument summary and the secret strings it withheld (so the
/// result summary can be scrubbed of them too).
pub fn summarize_args(tool: &str, args: &Value) -> (String, Vec<String>) {
    let mut withheld = Vec::new();
    let mut redacted = redact(args, &mut withheld);
    if tool == "interact" {
        redact_typed_text(args, &mut redacted, &mut withheld);
    }
    if let Some(src) = redacted.get_mut("source") {
        let len = args["source"].as_str().map(str::len).unwrap_or(0);
        *src = json!(format!("<{len} chars>"));
    }
    let text = serde_json::to_string(&shorten(&redacted, MAX_ARG_STRING)).unwrap_or_default();
    (truncate(&text, MAX_ARGS_CHARS), withheld)
}

/// `interact` `type` into a field whose finder looks secret: drop the text.
fn redact_typed_text(args: &Value, out: &mut Value, withheld: &mut Vec<String>) {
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

/// Replace values under secret-looking keys, `KEY=value` pairs with a secret
/// key (e.g. `--dart-define=API_TOKEN=…`) and token-like strings.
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

/// Remove every withheld secret from `text`.
pub fn scrub(text: &str, withheld: &[String]) -> String {
    withheld
        .iter()
        .filter(|w| w.len() >= 3)
        .fold(text.to_string(), |acc, w| acc.replace(w.as_str(), REDACTED))
}

/// Cap string lengths, list lengths and nesting depth of a JSON value.
pub fn shorten(v: &Value, max_str: usize) -> Value {
    shorten_depth(v, max_str, 0)
}

fn shorten_depth(v: &Value, max_str: usize, depth: usize) -> Value {
    match v {
        Value::String(s) => json!(truncate(s, max_str)),
        Value::Array(items) if depth >= 3 => json!(format!("[{} items]", items.len())),
        Value::Object(map) if depth >= 3 => json!(format!("{{{} fields}}", map.len())),
        Value::Array(items) => {
            let mut out: Vec<Value> = items
                .iter()
                .take(MAX_ITEMS)
                .map(|i| shorten_depth(i, max_str, depth + 1))
                .collect();
            if items.len() > MAX_ITEMS {
                out.push(json!(format!("… {} more", items.len() - MAX_ITEMS)));
            }
            Value::Array(out)
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .take(MAX_ITEMS * 2)
                .map(|(k, v)| (k.clone(), shorten_depth(v, max_str, depth + 1)))
                .collect(),
        ),
        other => other.clone(),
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
    fn typed_password_is_never_recorded() {
        let args = json!({"action": "type", "find": {"key": "password_field"}, "text": "hunter2!"});
        let (summary, withheld) = summarize_args("interact", &args);
        assert!(!summary.contains("hunter2"), "{summary}");
        assert!(summary.contains(REDACTED));
        assert!(summary.contains("password_field"));
        assert_eq!(scrub("typed hunter2! ok", &withheld), "typed [redacted] ok");
    }

    #[test]
    fn ordinary_typed_text_is_kept_but_capped() {
        let args = json!({"action": "type", "find": {"label": "Email"}, "text": "a@b.co"});
        let (summary, _) = summarize_args("interact", &args);
        assert!(summary.contains("a@b.co"), "{summary}");
        let long = "word ".repeat(100);
        let (summary, _) = summarize_args("interact", &json!({"action": "type", "text": long}));
        assert!(summary.chars().count() <= MAX_ARGS_CHARS);
    }

    #[test]
    fn secret_keys_defines_and_tokens_are_redacted() {
        let args = json!({
            "path": "app",
            "extra_args": ["--dart-define=API_TOKEN=abc123", "--dart-define=FLAVOR=dev"],
            "password": "pw",
            "note": "sk-live-1234567890abcdef",
        });
        let (summary, withheld) = summarize_args("run_app", &args);
        assert!(
            !summary.contains("abc123") && !summary.contains("sk-live"),
            "{summary}"
        );
        assert!(summary.contains("FLAVOR=dev"));
        assert!(withheld.contains(&"abc123".to_string()));
    }

    #[test]
    fn lint_source_is_not_copied() {
        let (summary, _) = summarize_args(
            "lint_file",
            &json!({"file_path": "a.dart", "source": "void main() {}"}),
        );
        assert!(summary.contains("<14 chars>"), "{summary}");
    }
}
