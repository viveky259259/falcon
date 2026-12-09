//! Turning a rule into the bytes of an HTTP response.

use anyhow::{Context, Result};
use std::io::Write;
use std::path::Path;

use super::rules::{resolve, MockRule};

/// A response ready to write.
#[derive(Debug, Clone, PartialEq)]
pub struct MockResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Build the response for `rule`. `body_file` is read now, so edits to the
/// file show up on the next request.
pub fn build_response(rule: &MockRule, base_dir: &Path) -> Result<MockResponse> {
    let (body, default_type) = if let Some(value) = &rule.body {
        (serde_json::to_vec(value)?, Some("application/json"))
    } else if let Some(text) = &rule.body_text {
        (text.clone().into_bytes(), Some("text/plain; charset=utf-8"))
    } else if let Some(file) = &rule.body_file {
        let path = resolve(base_dir, file);
        let bytes = std::fs::read(&path)
            .with_context(|| format!("Cannot read body_file {}", path.display()))?;
        (bytes, Some(content_type_for(&path)))
    } else {
        (Vec::new(), None)
    };
    let mut headers: Vec<(String, String)> = rule
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let has_type = headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));
    if let (false, Some(t)) = (has_type, default_type) {
        headers.push(("Content-Type".to_string(), t.to_string()));
    }
    if let Some(id) = &rule.id {
        headers.push(("X-Falcon-Mock".to_string(), id.clone()));
    }
    Ok(MockResponse {
        status: rule.status,
        headers,
        body,
    })
}

/// A JSON error response produced by the mock server itself.
pub fn error_response(status: u16, message: &str) -> MockResponse {
    MockResponse {
        status,
        headers: vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("X-Falcon-Mock".to_string(), "error".to_string()),
        ],
        body: serde_json::json!({ "falcon_mock_error": message })
            .to_string()
            .into_bytes(),
    }
}

fn content_type_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "json" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "xml" => "application/xml",
        "csv" => "text/csv",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// Write `resp` and mark the connection as closing. `head_only` (a `HEAD`
/// request, or a status that has no body) keeps the length but skips the body.
pub fn write_response(out: &mut impl Write, resp: &MockResponse, head_only: bool) -> Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\n", resp.status, reason(resp.status));
    for (k, v) in &resp.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    let no_body = head_only || resp.status < 200 || resp.status == 204 || resp.status == 304;
    if !(resp.status < 200 || resp.status == 204) {
        head.push_str(&format!("Content-Length: {}\r\n", resp.body.len()));
    }
    head.push_str("Connection: close\r\n\r\n");
    out.write_all(head.as_bytes())?;
    if !no_body {
        out.write_all(&resp.body)?;
    }
    out.flush()?;
    Ok(())
}

/// The reason phrase for common statuses.
pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        508 => "Loop Detected",
        _ => "Status",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rule(v: serde_json::Value) -> MockRule {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn json_body_gets_json_content_type_and_rule_id() {
        let mut r = rule(json!({"path": "/orders", "body": []}));
        r.id = Some("empty".into());
        let resp = build_response(&r, Path::new(".")).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, b"[]");
        assert!(resp
            .headers
            .contains(&("Content-Type".into(), "application/json".into())));
        assert!(resp
            .headers
            .contains(&("X-Falcon-Mock".into(), "empty".into())));
    }

    #[test]
    fn explicit_content_type_wins() {
        let r = rule(
            json!({"path": "/x", "body_text": "<p/>", "headers": {"content-type": "text/html"}}),
        );
        let resp = build_response(&r, Path::new(".")).unwrap();
        let types: Vec<_> = resp
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .collect();
        assert_eq!(types.len(), 1);
        assert_eq!(types[0].1, "text/html");
    }

    #[test]
    fn body_file_is_read_relative_to_base_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("orders.json"), "[1,2]").unwrap();
        let r = rule(json!({"path": "/o", "body_file": "orders.json", "status": 201}));
        let resp = build_response(&r, dir.path()).unwrap();
        assert_eq!(resp.body, b"[1,2]");
        assert_eq!(resp.status, 201);
        assert!(resp
            .headers
            .contains(&("Content-Type".into(), "application/json".into())));
    }

    #[test]
    fn written_response_has_length_and_closes() {
        let resp = error_response(500, "boom");
        let mut out = Vec::new();
        write_response(&mut out, &resp, false).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.starts_with("HTTP/1.1 500 Internal Server Error\r\n"),
            "{text}"
        );
        assert!(text.contains(&format!("Content-Length: {}\r\n", resp.body.len())));
        assert!(text.contains("Connection: close\r\n\r\n{"));
    }

    #[test]
    fn head_and_204_have_no_body() {
        let r = rule(json!({"path": "/x", "body": {"a": 1}}));
        let resp = build_response(&r, Path::new(".")).unwrap();
        let mut out = Vec::new();
        write_response(&mut out, &resp, true).unwrap();
        assert!(String::from_utf8(out).unwrap().ends_with("\r\n\r\n"));
        let r = rule(json!({"path": "/x", "status": 204}));
        let mut out = Vec::new();
        write_response(
            &mut out,
            &build_response(&r, Path::new(".")).unwrap(),
            false,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("Content-Length"), "{text}");
    }
}
