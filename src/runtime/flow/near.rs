//! Near matches: when a selector misses, list what is on screen that looks
//! like it (a typo in the text, a different key, the right label on another
//! widget type), so the failure says what to fix.

use serde_json::{json, Value};

use crate::runtime::interact::Finder;

/// Below this similarity an element is not worth listing.
const THRESHOLD: f64 = 0.5;

/// The elements of a `widget_tree`-style screen (`interact::describe`) most
/// like `finder`, best first, at most `limit`.
pub fn rank(finder: &Finder, elements: &[Value], limit: usize) -> Vec<Value> {
    let mut scored: Vec<(f64, &Value)> = elements
        .iter()
        .map(|e| (score(finder, e), e))
        .filter(|(s, _)| *s >= THRESHOLD)
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored
        .into_iter()
        .take(limit)
        .map(|(s, e)| {
            let mut out = json!({
                "type": e["type"],
                "label": e["label"],
                "similarity": (s * 100.0).round() / 100.0,
            });
            if let Some(key) = e["key"].as_str() {
                out["key"] = json!(key);
            }
            out
        })
        .collect()
}

fn score(finder: &Finder, element: &Value) -> f64 {
    let label = element["label"].as_str().unwrap_or("");
    let key = element["key"].as_str().unwrap_or("");
    let type_name = element["type"].as_str().unwrap_or("");
    let texts = [
        &finder.text,
        &finder.text_contains,
        &finder.label,
        &finder.tooltip,
    ];
    let mut best: f64 = 0.0;
    for q in texts.into_iter().flatten() {
        best = best.max(similarity(q, label)).max(similarity(q, key));
    }
    if let Some(k) = &finder.key {
        best = best.max(similarity(k, key)).max(similarity(k, label));
    }
    if let Some(t) = &finder.type_name {
        let s = similarity(t, type_name);
        // A type alone is a weak signal next to text; only lead with it
        // when the finder has nothing else.
        let only_type = texts.iter().all(|q| q.is_none()) && finder.key.is_none();
        best = if only_type {
            best.max(s)
        } else {
            best.max(s * 0.6)
        };
    }
    best
}

/// 1.0 for equal (ignoring case), high when one contains the other, else
/// based on edit distance.
pub fn similarity(a: &str, b: &str) -> f64 {
    let a = a.trim().to_lowercase();
    let b = b.trim().to_lowercase();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let (la, lb) = (a.chars().count() as f64, b.chars().count() as f64);
    if a.contains(&b) || b.contains(&a) {
        return 0.5 + 0.45 * la.min(lb) / la.max(lb);
    }
    let a: Vec<char> = a.chars().take(200).collect();
    let b: Vec<char> = b.chars().take(200).collect();
    1.0 - levenshtein(&a, &b) as f64 / a.len().max(b.len()) as f64
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Vec<Value> {
        vec![
            json!({"index": 0, "type": "Text", "label": "Sign in", "rect": [0, 0, 1, 1]}),
            json!({"index": 1, "type": "ElevatedButton", "label": "Sign up", "key": "signup_button"}),
            json!({"index": 2, "type": "Text", "label": "Forgot password?"}),
            json!({"index": 3, "type": "TextField", "label": "", "key": "email"}),
        ]
    }

    #[test]
    fn a_typo_ranks_the_intended_widget_first() {
        let finder = Finder {
            text: Some("Sign In ".into()),
            ..Finder::default()
        };
        let near = rank(&finder, &screen(), 5);
        assert_eq!(near[0]["label"], "Sign in");
        assert_eq!(near[0]["similarity"], 1.0);
        assert!(near.iter().all(|m| m["label"] != "Forgot password?"));
    }

    #[test]
    fn keys_match_keys_and_type_alone_matches_types() {
        let finder = Finder {
            key: Some("signup_btn".into()),
            ..Finder::default()
        };
        let near = rank(&finder, &screen(), 5);
        assert_eq!(near[0]["key"], "signup_button");
        let finder = Finder {
            type_name: Some("TextFormField".into()),
            ..Finder::default()
        };
        assert_eq!(rank(&finder, &screen(), 1)[0]["type"], "TextField");
    }

    #[test]
    fn nothing_similar_means_no_matches() {
        let finder = Finder {
            text: Some("Checkout".into()),
            ..Finder::default()
        };
        assert!(rank(&finder, &screen(), 5).is_empty());
        assert_eq!(similarity("", "x"), 0.0);
        assert_eq!(levenshtein(&['a', 'b'], &['b']), 1);
    }
}
