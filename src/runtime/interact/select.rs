//! Reading results from the app and choosing which widget to act on.

use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::Value;

use super::dart::{FIELD_SEP, RECORD_SEP};
use super::Finder;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Candidate {
    pub index: usize,
    #[serde(rename = "type")]
    pub type_name: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub rect: [f64; 4],
    /// `true` when a tap at its centre would reach it, `None` if unknown.
    pub hittable: Option<bool>,
}

/// Split a result string into records of fields, failing on an `ERR` record.
pub(super) fn records(raw: &str) -> Result<Vec<Vec<String>>> {
    let recs: Vec<Vec<String>> = raw
        .split(RECORD_SEP)
        .map(|r| r.split(FIELD_SEP).map(str::to_string).collect())
        .collect();
    match recs.first().and_then(|r| r.first()).map(String::as_str) {
        Some("ERR") => bail!("{}", recs[0].get(1).cloned().unwrap_or_default()),
        Some("OK") | Some("DONE") | Some("SCREEN") => Ok(recs),
        _ => bail!("Unexpected result from the app: {raw}"),
    }
}

pub(super) fn num(fields: &[String], i: usize) -> f64 {
    fields.get(i).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

pub(super) fn hittable(flag: Option<&String>) -> Option<bool> {
    match flag.map(String::as_str) {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    }
}

pub(super) fn parse_candidates(recs: &[Vec<String>]) -> Vec<Candidate> {
    recs.iter()
        .skip(1)
        .enumerate()
        .map(|(index, f)| Candidate {
            index,
            type_name: f.first().cloned().unwrap_or_default(),
            label: f.get(1).cloned().unwrap_or_default(),
            key: f.get(7).filter(|k| !k.is_empty()).cloned(),
            rect: [num(f, 2), num(f, 3), num(f, 4), num(f, 5)],
            hittable: hittable(f.get(6)),
        })
        .collect()
}

/// Drop elements a tap could not reach (under another route or a modal
/// barrier) and number the rest. Returns the kept elements and how many
/// were dropped.
pub fn visible_only(all: Vec<Candidate>) -> (Vec<Candidate>, usize) {
    let total = all.len();
    let kept: Vec<Candidate> = all
        .into_iter()
        .filter(|c| c.hittable != Some(false))
        .enumerate()
        .map(|(index, c)| Candidate { index, ..c })
        .collect();
    let covered = total - kept.len();
    (kept, covered)
}

/// Pick the candidate to act on, refusing ambiguous or empty matches.
pub fn choose(cands: &[Candidate], index: Option<usize>, finder: &Finder) -> Result<usize> {
    if let Some(i) = index {
        if i < cands.len() {
            return Ok(i);
        }
        bail!(
            "index {i} is out of range: {} widget(s) match {}",
            cands.len(),
            describe_finder(finder)
        );
    }
    let hittable: Vec<&Candidate> = cands.iter().filter(|c| c.hittable != Some(false)).collect();
    match (cands.len(), hittable.len()) {
        (0, _) => bail!("No widget on screen matches {}", describe_finder(finder)),
        (_, 0) => bail!(
            "Every widget matching {} is covered by another screen or dialog; nothing was tapped",
            describe_finder(finder)
        ),
        (1, _) => Ok(0),
        (_, 1) => Ok(hittable[0].index),
        _ => bail!(
            "{} widgets match {}; nothing was tapped. Pass `index` to pick one:\n{}",
            cands.len(),
            describe_finder(finder),
            serde_json::to_string_pretty(cands).unwrap_or_default()
        ),
    }
}

pub(super) fn describe_finder(finder: &Finder) -> String {
    serde_json::to_string(finder).unwrap_or_default()
}

pub(super) fn labels(screen: &Value) -> Vec<String> {
    screen["elements"]
        .as_array()
        .map(|els| {
            els.iter()
                .filter(|e| !e["label"].as_str().unwrap_or("").is_empty())
                .map(|e| {
                    format!(
                        "{}: {}",
                        e["type"].as_str().unwrap_or(""),
                        e["label"].as_str().unwrap_or("")
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// How much of the screen `interact` returns after acting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenDetail {
    /// What appeared, disappeared, and keyed widgets whose text changed.
    #[default]
    Changes,
    /// [`ScreenDetail::Changes`] plus every element on screen afterwards.
    Full,
    /// Only what was acted on.
    None,
}

impl ScreenDetail {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "changes" => Some(Self::Changes),
            "full" => Some(Self::Full),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// The widget acted on, as `interact` reports it. `match_index` is its place
/// among the widgets `find` matched (what `index` picks); `screen_index` is
/// the number `widget_tree` gives the same element, when it is listed there.
pub(super) fn target_json(cand: &Candidate, screen: &Value) -> Value {
    let mut out = serde_json::to_value(cand).unwrap_or_default();
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    obj.remove("index");
    obj.insert("match_index".into(), cand.index.into());
    let listed = screen["elements"].as_array().and_then(|els| {
        els.iter()
            .find(|e| e["type"] == cand.type_name.as_str() && same_rect(&e["rect"], &cand.rect))
    });
    if let Some(e) = listed {
        obj.insert("screen_index".into(), e["index"].clone());
        if cand.key.is_none() {
            if let Some(key) = e["key"].as_str() {
                obj.insert("key".into(), key.into());
            }
        }
    }
    out
}

fn same_rect(rect: &Value, other: &[f64; 4]) -> bool {
    rect.as_array().is_some_and(|r| {
        r.len() == 4
            && r.iter()
                .zip(other)
                .all(|(a, b)| a.as_f64().is_some_and(|a| (a - b).abs() < 0.05))
    })
}

/// Keyed widgets whose text differs between two screens, such as a display
/// going from `0` to `15`: `[{key, before, after}]`.
pub(super) fn keyed_changes(before: &Value, after: &Value) -> Vec<Value> {
    let keyed = |screen: &Value| -> Vec<(String, String)> {
        screen["elements"]
            .as_array()
            .map(|els| {
                els.iter()
                    .filter_map(|e| {
                        let key = e["key"].as_str().filter(|k| !k.is_empty())?;
                        Some((
                            key.to_string(),
                            e["label"].as_str().unwrap_or("").to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let before = keyed(before);
    keyed(after)
        .into_iter()
        .filter_map(|(key, now)| {
            let (_, was) = before.iter().find(|(k, _)| *k == key)?;
            (*was != now).then(|| serde_json::json!({ "key": key, "before": was, "after": now }))
        })
        .collect()
}

/// What changed between two screens, at the requested detail.
pub(super) fn screen_outcome(
    before: &Value,
    after: &Value,
    detail: ScreenDetail,
) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    if detail == ScreenDetail::None {
        return out;
    }
    let (appeared, disappeared) = label_changes(&labels(before), &labels(after));
    out.insert("appeared".into(), appeared.into());
    out.insert("disappeared".into(), disappeared.into());
    out.insert("changed".into(), keyed_changes(before, after).into());
    if detail == ScreenDetail::Full {
        out.insert("screen_after".into(), after["elements"].clone());
    }
    out
}

/// Labels present in `after` but not `before` (as a multiset), and the reverse.
pub fn label_changes(before: &[String], after: &[String]) -> (Vec<String>, Vec<String>) {
    let minus = |a: &[String], b: &[String]| {
        let mut rest = b.to_vec();
        a.iter()
            .filter(|x| match rest.iter().position(|y| y == *x) {
                Some(p) => {
                    rest.remove(p);
                    false
                }
                None => true,
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    (minus(after, before), minus(before, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(els: serde_json::Value) -> Value {
        serde_json::json!({ "elements": els })
    }

    #[test]
    fn keyed_changes_report_text_changes_by_key() {
        let before = screen(serde_json::json!([
            {"index": 0, "type": "Text", "label": "0", "key": "display", "rect": [0, 0, 10, 10]},
            {"index": 1, "type": "Text", "label": "Hi", "rect": [0, 20, 10, 10]}
        ]));
        let after = screen(serde_json::json!([
            {"index": 0, "type": "Text", "label": "15", "key": "display", "rect": [0, 0, 10, 10]},
            {"index": 1, "type": "Text", "label": "Bye", "rect": [0, 20, 10, 10]}
        ]));
        assert_eq!(
            keyed_changes(&before, &after),
            vec![serde_json::json!({"key": "display", "before": "0", "after": "15"})]
        );
        let out = screen_outcome(&before, &after, ScreenDetail::Changes);
        assert!(out.contains_key("appeared") && !out.contains_key("screen_after"));
        assert!(screen_outcome(&before, &after, ScreenDetail::Full).contains_key("screen_after"));
        assert!(screen_outcome(&before, &after, ScreenDetail::None).is_empty());
    }

    #[test]
    fn target_reports_match_and_screen_index_and_key() {
        let cand = Candidate {
            index: 0,
            type_name: "FilledButton".into(),
            label: "1".into(),
            key: None,
            rect: [10.0, 20.0, 30.0, 40.0],
            hittable: Some(true),
        };
        let shown = screen(serde_json::json!([
            {"index": 4, "type": "Text", "label": "1", "rect": [10.0, 20.0, 30.0, 40.0]},
            {"index": 11, "type": "FilledButton", "label": "1", "key": "btn_1", "rect": [10.0, 20.0, 30.0, 40.0]}
        ]));
        let t = target_json(&cand, &shown);
        assert_eq!(t["match_index"], 0);
        assert_eq!(t["screen_index"], 11);
        assert_eq!(t["key"], "btn_1");
        assert!(t.get("index").is_none());
    }

    fn cand(index: usize, hit: Option<bool>) -> Candidate {
        Candidate {
            index,
            type_name: "Text".into(),
            label: "x".into(),
            key: None,
            rect: [0.0; 4],
            hittable: hit,
        }
    }
    #[test]
    fn records_surface_app_errors() {
        let err = records("ERR\u{1f}no root").unwrap_err();
        assert_eq!(err.to_string(), "no root");
        assert!(records("garbage").is_err());
    }

    #[test]
    fn parse_candidates_reads_rect_and_hittable() {
        let recs = records("OK\u{1e}Text\u{1f}Hi\u{1f}1\u{1f}2\u{1f}3\u{1f}4\u{1f}0").unwrap();
        let c = parse_candidates(&recs);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].rect, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(c[0].hittable, Some(false));
    }

    #[test]
    fn choose_refuses_ambiguity_and_empty() {
        let f = Finder::default();
        assert!(choose(&[], None, &f)
            .unwrap_err()
            .to_string()
            .contains("No widget"));
        let two = [cand(0, Some(true)), cand(1, Some(true))];
        assert!(choose(&two, None, &f)
            .unwrap_err()
            .to_string()
            .contains("Pass `index`"));
        assert_eq!(choose(&two, Some(1), &f).unwrap(), 1);
        assert!(choose(&two, Some(5), &f).is_err());
    }

    #[test]
    fn choose_refuses_covered_widgets() {
        let err = choose(&[cand(0, Some(false))], None, &Finder::default()).unwrap_err();
        assert!(err.to_string().contains("covered"));
    }

    #[test]
    fn choose_prefers_the_only_hittable_match() {
        let f = Finder::default();
        let c = [cand(0, Some(false)), cand(1, Some(true))];
        assert_eq!(choose(&c, None, &f).unwrap(), 1);
    }

    #[test]
    fn visible_only_drops_covered_elements_and_renumbers() {
        let (kept, covered) = visible_only(vec![
            cand(0, Some(false)),
            cand(1, Some(true)),
            cand(2, None),
        ]);
        assert_eq!(covered, 1);
        assert_eq!(kept.iter().map(|c| c.index).collect::<Vec<_>>(), vec![0, 1]);
    }

    #[test]
    fn label_changes_is_a_multiset_difference() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (added, removed) =
            label_changes(&s(&["Text: 0", "Text: a"]), &s(&["Text: 1", "Text: a"]));
        assert_eq!(added, s(&["Text: 1"]));
        assert_eq!(removed, s(&["Text: 0"]));
    }
}
