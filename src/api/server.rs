//! Falcon HTTP API server.
//!
//! Endpoints:
//! - `POST /analyze` — analyze a project or source code
//! - `POST /score` — calculate AI Code Quality Score
//! - `POST /check-file` — analyze a single file's source
//! - `GET /health` — health check
//! - `GET /tools` — list available analysis capabilities
//!
//! Every endpoint except `/health` requires a bearer token (see `auth`). The
//! server binds loopback only unless the caller passes `allow_remote`.

use serde::{Deserialize, Serialize};
use std::net::TcpListener;

#[derive(Debug, Deserialize)]
struct AnalyzeRequest {
    path: Option<String>,
    source: Option<String>,
    file_name: Option<String>,
    preset: Option<String>,
    include_score: Option<bool>,
}

#[derive(Debug, Serialize)]
struct ApiResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Start the Falcon HTTP API server.
///
/// Refuses a non-loopback `host` unless `allow_remote` is set, and requires a
/// bearer token on every endpoint except `GET /health`.
/// Requests may only analyze directories inside `root`.
pub fn start_api_server(
    host: &str,
    port: u16,
    allow_remote: bool,
    root: &std::path::Path,
) -> anyhow::Result<()> {
    if !super::auth::is_loopback_host(host) && !allow_remote {
        anyhow::bail!(
            "refusing to bind the API to non-loopback host `{host}`; \
             pass --allow-remote if other machines must reach it"
        );
    }
    let root = std::sync::Arc::new(super::paths::canonical_root(root)?);
    let (token, source) = super::auth::resolve_token()?;
    let listener = TcpListener::bind(format!("{}:{}", host, port))?;
    // Report the port actually bound, so `--port 0` announces the one the OS chose.
    let addr = format!("{}:{}", host, listener.local_addr()?.port());

    eprintln!(
        "  Root: {} (requests may only analyze paths inside it)",
        root.display()
    );
    print_banner(
        &addr,
        &token,
        &source,
        allow_remote && !super::auth::is_loopback_host(host),
    );

    let token = std::sync::Arc::new(token);
    let (sender, receiver) = std::sync::mpsc::sync_channel::<std::net::TcpStream>(32);
    let receiver = std::sync::Arc::new(std::sync::Mutex::new(receiver));
    for _ in 0..8 {
        let receiver = receiver.clone();
        let token = token.clone();
        let root = root.clone();
        std::thread::spawn(move || loop {
            let stream = match receiver.lock() {
                Ok(queue) => queue.recv(),
                Err(_) => return,
            };
            let Ok(mut stream) = stream else {
                return;
            };
            if let Err(error) = stream
                .set_read_timeout(Some(super::http::CLIENT_TIMEOUT))
                .and_then(|_| stream.set_write_timeout(Some(super::http::CLIENT_TIMEOUT)))
            {
                log::warn!("Could not set client timeout: {}", error);
                continue;
            }
            if let Err(error) = handle_connection(&mut stream, &token, &root) {
                log::warn!("Request handling error: {}", error);
            }
        });
    }
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                if let Err(error) = sender.try_send(stream) {
                    log::warn!("Client queue unavailable: {}", error);
                }
            }
            Err(error) => log::warn!("Connection error: {}", error),
        }
    }

    Ok(())
}

fn print_banner(addr: &str, token: &str, source: &super::auth::TokenSource, remote: bool) {
    eprintln!("  Falcon API server listening on http://{}", addr);
    eprintln!("  Endpoints:");
    eprintln!("    POST /analyze      — analyze a project or source");
    eprintln!("    POST /score        — AI Code Quality Score");
    eprintln!("    POST /check-file   — analyze single file source");
    eprintln!("    GET  /health       — health check (no token needed)");
    eprintln!("    GET  /tools        — list capabilities");
    eprintln!("  Auth: send `Authorization: Bearer <token>` and, on POST,");
    eprintln!("        `Content-Type: application/json`.");
    match source {
        super::auth::TokenSource::Environment => {
            eprintln!("  Token: from {}", super::auth::TOKEN_ENV)
        }
        super::auth::TokenSource::Generated => {
            eprintln!("  Token: {token}");
            eprintln!(
                "         (generated for this run; set {} to pin one)",
                super::auth::TOKEN_ENV
            );
        }
    }
    if remote {
        eprintln!("  Warning: listening beyond loopback over plain HTTP; the token");
        eprintln!("           travels unencrypted. Put a TLS proxy in front of it.");
    }
}

fn handle_connection(
    stream: &mut std::net::TcpStream,
    token: &str,
    root: &std::path::Path,
) -> anyhow::Result<()> {
    let request = match super::http::read_request(stream) {
        Ok(request) => request,
        Err((status, error)) => {
            let body = serde_json::to_string(&ApiResponse {
                success: false,
                data: None,
                error: Some(error),
            })?;
            super::http::write_response(stream, status, &body)?;
            super::http::close_after_rejection(stream);
            return Ok(());
        }
    };

    let (method, path, body) = parse_http_request(&request);

    if let Err((status, error)) = super::auth::check_request(&request, &method, &path, token) {
        let body = serde_json::to_string(&ApiResponse {
            success: false,
            data: None,
            error: Some(error.to_string()),
        })?;
        super::http::write_response(stream, status, &body)?;
        return Ok(());
    }

    let (status, response_body) = match (method.as_str(), path.as_str()) {
        ("GET", "/health") => {
            let resp = ApiResponse {
                success: true,
                data: Some(serde_json::json!({
                    "status": "ok",
                    "version": env!("CARGO_PKG_VERSION"),
                    "name": "falcon"
                })),
                error: None,
            };
            ("200 OK", serde_json::to_string_pretty(&resp)?)
        }

        ("GET", "/tools") => {
            // This HTTP bridge can be exposed beyond loopback (`--allow-remote`)
            // and never dispatches tool calls, so it must never advertise
            // `doctor` as capable of installing anything — `Trust::Remote`
            // relabels it diagnosis-only.
            let tools = crate::mcp::tools::list_tools_for(crate::doctor::Trust::Remote);
            let resp = ApiResponse {
                success: true,
                data: Some(serde_json::json!({ "tools": tools })),
                error: None,
            };
            ("200 OK", serde_json::to_string_pretty(&resp)?)
        }

        ("POST", "/analyze") => handle_analyze(&body, root)?,

        ("POST", "/score") => handle_score(&body, root)?,

        ("POST", "/check-file") => handle_check_file(&body)?,

        _ => {
            let resp = ApiResponse {
                success: false,
                data: None,
                error: Some(format!("Not found: {} {}", method, path)),
            };
            ("404 Not Found", serde_json::to_string_pretty(&resp)?)
        }
    };

    super::http::write_response(stream, status, &response_body)?;

    Ok(())
}

fn forbidden_path() -> anyhow::Result<(&'static str, String)> {
    let resp = ApiResponse {
        success: false,
        data: None,
        error: Some(super::paths::OUTSIDE_ROOT.to_string()),
    };
    Ok(("403 Forbidden", serde_json::to_string_pretty(&resp)?))
}

fn parse_http_request(raw: &str) -> (String, String, String) {
    let lines: Vec<&str> = raw.split("\r\n").collect();
    let first_line = lines.first().unwrap_or(&"");
    let parts: Vec<&str> = first_line.split_whitespace().collect();

    let method = parts.first().unwrap_or(&"GET").to_string();
    // Route on the path alone: `/health?probe=1` is still `/health`.
    let target = parts.get(1).unwrap_or(&"/");
    let path = target.split(['?', '#']).next().unwrap_or("/").to_string();

    let body = if let Some(pos) = raw.find("\r\n\r\n") {
        raw[pos + 4..].to_string()
    } else {
        String::new()
    };

    (method, path, body)
}

fn handle_analyze(body: &str, root: &std::path::Path) -> anyhow::Result<(&'static str, String)> {
    let req: AnalyzeRequest = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => {
            let resp = ApiResponse {
                success: false,
                data: None,
                error: Some(format!("Invalid JSON: {}", e)),
            };
            return Ok(("400 Bad Request", serde_json::to_string_pretty(&resp)?));
        }
    };

    if let Some(ref source) = req.source {
        let file_name = req.file_name.as_deref().unwrap_or("input.dart");
        let sdk = crate::sdk::FalconSdk::new();
        match sdk.analyze_source(source, file_name) {
            Ok(issues) => {
                let resp = ApiResponse {
                    success: true,
                    data: Some(serde_json::json!({
                        "file": file_name,
                        "issue_count": issues.len(),
                        "issues": issues
                    })),
                    error: None,
                };
                Ok(("200 OK", serde_json::to_string_pretty(&resp)?))
            }
            Err(e) => {
                let resp = ApiResponse {
                    success: false,
                    data: None,
                    error: Some(e.to_string()),
                };
                Ok((
                    "500 Internal Server Error",
                    serde_json::to_string_pretty(&resp)?,
                ))
            }
        }
    } else if let Some(ref requested) = req.path {
        let Some(path) = super::paths::confine(root, requested) else {
            return forbidden_path();
        };
        if let Some(preset) = req.preset.as_deref() {
            if crate::plugins::presets::get_preset(preset).is_none() {
                let resp = ApiResponse {
                    success: false,
                    data: None,
                    error: Some(crate::plugins::presets::unknown_preset_message(preset)),
                };
                return Ok(("400 Bad Request", serde_json::to_string_pretty(&resp)?));
            }
        }
        let sdk = crate::sdk::FalconSdk::new();
        let opts = crate::sdk::AnalysisOptions {
            preset: req.preset,
            include_score: req.include_score.unwrap_or(false),
            ..Default::default()
        };
        match sdk.analyze_project(&path, Some(opts)) {
            Ok(result) => {
                let resp = ApiResponse {
                    success: true,
                    data: Some(serde_json::to_value(&result)?),
                    error: None,
                };
                Ok(("200 OK", serde_json::to_string_pretty(&resp)?))
            }
            Err(e) => {
                let resp = ApiResponse {
                    success: false,
                    data: None,
                    error: Some(e.to_string()),
                };
                Ok((
                    "500 Internal Server Error",
                    serde_json::to_string_pretty(&resp)?,
                ))
            }
        }
    } else {
        let resp = ApiResponse {
            success: false,
            data: None,
            error: Some("Provide 'path' (project directory) or 'source' (Dart code)".to_string()),
        };
        Ok(("400 Bad Request", serde_json::to_string_pretty(&resp)?))
    }
}

fn handle_score(body: &str, root: &std::path::Path) -> anyhow::Result<(&'static str, String)> {
    #[derive(Deserialize)]
    struct ScoreRequest {
        path: String,
    }

    let req: ScoreRequest = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => {
            let resp = ApiResponse {
                success: false,
                data: None,
                error: Some(format!("Invalid JSON: {}", e)),
            };
            return Ok(("400 Bad Request", serde_json::to_string_pretty(&resp)?));
        }
    };

    let Some(path) = super::paths::confine(root, &req.path) else {
        return forbidden_path();
    };
    let sdk = crate::sdk::FalconSdk::new();
    match sdk.score_project(&path) {
        Ok(score) => {
            let resp = ApiResponse {
                success: true,
                data: Some(serde_json::to_value(&score)?),
                error: None,
            };
            Ok(("200 OK", serde_json::to_string_pretty(&resp)?))
        }
        Err(e) => {
            let resp = ApiResponse {
                success: false,
                data: None,
                error: Some(e.to_string()),
            };
            Ok((
                "500 Internal Server Error",
                serde_json::to_string_pretty(&resp)?,
            ))
        }
    }
}

fn handle_check_file(body: &str) -> anyhow::Result<(&'static str, String)> {
    #[derive(Deserialize)]
    struct CheckFileRequest {
        source: String,
        #[serde(default = "default_file_name")]
        file_name: String,
    }
    fn default_file_name() -> String {
        "input.dart".to_string()
    }

    let req: CheckFileRequest = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => {
            let resp = ApiResponse {
                success: false,
                data: None,
                error: Some(format!("Invalid JSON: {}", e)),
            };
            return Ok(("400 Bad Request", serde_json::to_string_pretty(&resp)?));
        }
    };

    let sdk = crate::sdk::FalconSdk::new();
    match sdk.analyze_source(&req.source, &req.file_name) {
        Ok(issues) => {
            let resp = ApiResponse {
                success: true,
                data: Some(serde_json::json!({
                    "file": req.file_name,
                    "issue_count": issues.len(),
                    "issues": issues
                })),
                error: None,
            };
            Ok(("200 OK", serde_json::to_string_pretty(&resp)?))
        }
        Err(e) => {
            let resp = ApiResponse {
                success: false,
                data: None,
                error: Some(e.to_string()),
            };
            Ok((
                "500 Internal Server Error",
                serde_json::to_string_pretty(&resp)?,
            ))
        }
    }
}

#[cfg(test)]
mod tests;
