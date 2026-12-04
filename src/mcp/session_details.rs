//! Tool-specific facts kept with each session step: a one-line result
//! summary, the screenshots a call wrote, and the details the report shows
//! in its own sections (reload outcome, verify result, metric values, error
//! lines from logs).

use serde_json::{json, Map, Value};

use super::session_state::looks_like_error;
use super::session_summary::{
    shorten, truncate, MAX_ARG_STRING, MAX_DETAIL_STRING, MAX_ITEMS, MAX_SUMMARY_CHARS,
};

/// `k=v` pairs for the scalar top-level fields of an object.
fn scalar_pairs(v: &Value, limit: usize) -> String {
    v.as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| !k.starts_with('_'))
                .filter_map(|(k, v)| match v {
                    Value::String(s) => Some(format!("{k}={}", truncate(s, 60))),
                    Value::Number(n) => Some(format!("{k}={n}")),
                    Value::Bool(b) => Some(format!("{k}={b}")),
                    _ => None,
                })
                .take(limit)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

/// One line saying what a successful call returned.
pub fn summarize_result(tool: &str, result: &Value) -> String {
    let s = match tool {
        "screenshot" => format!(
            "PNG via {}, {} bytes",
            result["method"].as_str().unwrap_or("?"),
            result["byte_count"].as_u64().unwrap_or(0)
        ),
        "reload" => {
            let errors = result["errors_since_reload"].as_array().map_or(0, Vec::len);
            format!(
                "{} via {}: {}{}",
                result["mode"].as_str().unwrap_or("reload"),
                result["via"].as_str().unwrap_or("?"),
                if reload_ok(result) {
                    "compiled"
                } else {
                    "failed"
                },
                if errors > 0 {
                    format!(", {errors} error line(s) after")
                } else {
                    String::new()
                }
            )
        }
        "interact" => {
            let w = &result["target"]["widget"];
            let what = [w["type"].as_str(), w["label"].as_str()]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            format!(
                "acted on {}; {} appeared, {} disappeared",
                if what.is_empty() { "target" } else { &what },
                result["appeared"].as_array().map_or(0, Vec::len),
                result["disappeared"].as_array().map_or(0, Vec::len)
            )
        }
        "logs" => {
            let lines = result["lines"].as_array().map_or(0, Vec::len);
            format!(
                "{lines} line(s), {} error line(s)",
                error_lines(result).len()
            )
        }
        "widget_tree" => format!(
            "{} element(s) on screen",
            result["elements"].as_array().map_or(0, Vec::len)
        ),
        "verify" => format!(
            "status {}, exit code {}",
            result["status"].as_str().unwrap_or("?"),
            result["exit_code"]
        ),
        _ => scalar_pairs(result, 6),
    };
    truncate(&s, MAX_SUMMARY_CHARS)
}

fn reload_ok(result: &Value) -> bool {
    result["success"].as_bool().unwrap_or(false)
}

/// Error lines in a `logs` result.
fn error_lines(result: &Value) -> Vec<Value> {
    result["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| {
            l["error"].as_bool().unwrap_or(false)
                || l["text"].as_str().is_some_and(looks_like_error)
        })
        .filter_map(|l| l["text"].as_str())
        .take(MAX_ITEMS)
        .map(|t| json!(truncate(t, MAX_DETAIL_STRING)))
        .collect()
}

/// Tool-specific facts the report shows in its own sections.
pub fn details(tool: &str, args: &Value, result: &Result<Value, String>) -> Value {
    match (tool, result) {
        ("reload", Ok(r)) => json!({
            "mode": r["mode"].as_str().unwrap_or(reload_mode(args)),
            "via": r["via"],
            "compiled": reload_ok(r),
            "elapsed_ms": r["elapsed_ms"],
            "message": r["message"],
            "errors": shorten(&r["errors_since_reload"], MAX_DETAIL_STRING),
        }),
        ("reload", Err(e)) => json!({
            "mode": reload_mode(args),
            "compiled": false,
            "message": truncate(e, MAX_DETAIL_STRING),
        }),
        ("verify", Ok(r)) => json!({
            "status": r["status"],
            "exit_code": r["exit_code"],
            "elapsed_ms": r["elapsed_ms"],
            "tests": shorten(&r["tests"], MAX_DETAIL_STRING),
            "problems": shorten(&r["problems"], MAX_DETAIL_STRING),
            "target": r["target"],
            "output_dir": r["output_dir"],
        }),
        ("verify", Err(e)) => {
            json!({ "status": "error", "message": truncate(e, MAX_DETAIL_STRING) })
        }
        ("app_metrics", Ok(r)) => json!({
            "kind": args["kind"],
            "metrics": metric_values(r),
        }),
        ("logs", Ok(r)) => {
            let errors = error_lines(r);
            if errors.is_empty() {
                Value::Null
            } else {
                json!({ "error_lines": errors })
            }
        }
        ("journey", Ok(r)) => json!({
            "distinct_screens": shorten(&r["distinct_screens"], MAX_ARG_STRING),
            "html_path": r["html_path"],
        }),
        _ => Value::Null,
    }
}

fn reload_mode(args: &Value) -> &'static str {
    if args["full_restart"].as_bool().unwrap_or(false) {
        "restart"
    } else {
        "reload"
    }
}

/// Scalar metric values, one level deep (`memory.heap_mb`), capped.
fn metric_values(r: &Value) -> Value {
    let mut out = Map::new();
    let Some(map) = r.as_object() else {
        return Value::Object(out);
    };
    for (k, v) in map {
        if matches!(k.as_str(), "vm_service_uri" | "isolate_id") {
            continue;
        }
        match v {
            Value::Number(_) | Value::Bool(_) => {
                out.insert(k.clone(), v.clone());
            }
            Value::String(s) => {
                out.insert(k.clone(), json!(truncate(s, MAX_ARG_STRING)));
            }
            Value::Object(inner) => {
                for (ik, iv) in inner {
                    if iv.is_number() || iv.is_boolean() {
                        out.insert(format!("{k}.{ik}"), iv.clone());
                    }
                }
            }
            Value::Array(items) => {
                out.insert(format!("{k}.count"), json!(items.len()));
            }
            Value::Null => {}
        }
        if out.len() >= 24 {
            break;
        }
    }
    Value::Object(out)
}

/// Paths of PNGs a call wrote.
pub fn screenshots(tool: &str, result: &Value) -> Vec<String> {
    match tool {
        "screenshot" => result["output_path"]
            .as_str()
            .map(|p| vec![p.to_string()])
            .unwrap_or_default(),
        "journey" => {
            let dir = std::path::Path::new(result["output_dir"].as_str().unwrap_or(""));
            result["steps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| s["is_new_screen"].as_bool().unwrap_or(false))
                .filter_map(|s| s["screenshot_file"].as_str())
                .map(|f| {
                    let p = std::path::Path::new(f);
                    if p.is_absolute() {
                        p.display().to_string()
                    } else {
                        dir.join(p).display().to_string()
                    }
                })
                .take(10)
                .collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_details_and_screenshot_paths() {
        let r = json!({"mode": "reload", "via": "flutter run", "success": false, "errors_since_reload": ["x"]});
        let d = details("reload", &json!({}), &Ok(r.clone()));
        assert_eq!(d["compiled"], false);
        assert!(summarize_result("reload", &r).contains("failed"));
        let shot = json!({"output_path": "/tmp/a.png", "method": "rasterizer", "byte_count": 5});
        assert_eq!(
            screenshots("screenshot", &shot),
            vec!["/tmp/a.png".to_string()]
        );
        let journey = json!({"output_dir": "/j", "steps": [
            {"is_new_screen": true, "screenshot_file": "s1.png"},
            {"is_new_screen": false, "screenshot_file": "s2.png"}
        ]});
        assert_eq!(
            screenshots("journey", &journey),
            vec![std::path::Path::new("/j")
                .join("s1.png")
                .to_string_lossy()
                .into_owned()]
        );
    }

    #[test]
    fn logs_keep_only_error_lines() {
        let logs = json!({"lines": [
            {"text": "ok", "error": false},
            {"text": "Exception: x", "error": false},
            {"text": "boom", "error": true}
        ]});
        assert_eq!(
            details("logs", &json!({}), &Ok(logs.clone()))["error_lines"],
            json!(["Exception: x", "boom"])
        );
        assert_eq!(
            summarize_result("logs", &logs),
            "3 line(s), 2 error line(s)"
        );
    }

    #[test]
    fn metrics_are_flattened_and_capped() {
        let r = json!({"vm_service_uri": "ws://x", "heap_mb": 41.5,
            "frames": {"total": 120, "jank": 3, "name": "x"}, "routes": [1, 2]});
        let d = details("app_metrics", &json!({"kind": "memory"}), &Ok(r));
        assert_eq!(d["kind"], "memory");
        assert_eq!(
            d["metrics"],
            json!({"heap_mb": 41.5, "frames.total": 120, "frames.jank": 3, "routes.count": 2})
        );
    }
}
