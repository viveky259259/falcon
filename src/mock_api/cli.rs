//! `falcon mock serve`: run the mock server from a rules file until Ctrl-C,
//! optionally hooking a running debug app.

use anyhow::{bail, Context, Result};
use std::path::PathBuf;

use super::app_hook::{hook_app, unhook_app};
use super::rules::load_rules_file;
use super::server::{MockServer, ServerConfig};
use super::wire::Target;

pub struct ServeOptions {
    pub rules: PathBuf,
    pub host: String,
    pub port: u16,
    pub allow_remote: bool,
    /// Base URL for unmatched requests from clients that do not name their
    /// destination, e.g. `https://api.example.com`.
    pub upstream: Option<String>,
    /// VM Service URI of a debug app to hook while serving.
    pub attach: Option<String>,
}

/// Parse an upstream base URL into a destination.
pub fn parse_upstream(raw: &str) -> Result<Target> {
    let url = url::Url::parse(raw).with_context(|| format!("invalid upstream URL `{raw}`"))?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("upstream must be an http:// or https:// URL");
    }
    Ok(Target {
        scheme: url.scheme().to_string(),
        host: url
            .host_str()
            .context("upstream URL has no host")?
            .to_string(),
        port: url
            .port_or_known_default()
            .context("upstream URL has no port")?,
    })
}

pub fn serve(opts: ServeOptions) -> Result<()> {
    let rules = load_rules_file(&opts.rules)?;
    let base_dir = opts
        .rules
        .parent()
        .map(|p| p.to_path_buf())
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    let upstream = opts.upstream.as_deref().map(parse_upstream).transpose()?;
    let server = MockServer::start(
        ServerConfig {
            host: opts.host,
            port: opts.port,
            allow_remote: opts.allow_remote,
            upstream,
            base_dir,
            echo: true,
        },
        rules,
    )?;
    let addr = server.addr();
    eprintln!("  Falcon mock server listening on http://{addr}");
    for rule in server.rules() {
        eprintln!(
            "    {:<10} {}",
            rule.id.as_deref().unwrap_or(""),
            rule.summary()
        );
    }
    let rt = tokio::runtime::Runtime::new()?;
    let hook = match &opts.attach {
        Some(uri) => {
            let hook = rt.block_on(hook_app(uri, addr.port(), None))?;
            eprintln!(
                "  Hooked the app ({}, {} existing HTTP clients); it now dials {}",
                hook.os, hook.patched_clients, hook.address
            );
            for note in &hook.notes {
                eprintln!("  Note: {note}");
            }
            Some(hook)
        }
        None => None,
    };
    eprintln!("  Press Ctrl-C to stop.");
    rt.block_on(tokio::signal::ctrl_c())
        .context("cannot wait for Ctrl-C")?;
    if let Some(hook) = hook {
        let done = rt.block_on(unhook_app(&hook, addr.port()));
        eprintln!(
            "  Unhooked the app (override restored: {}, clients restored: {})",
            done.override_restored, done.clients_restored
        );
        for w in done.warnings {
            eprintln!("  Warning: {w}");
        }
    }
    server.stop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_urls_are_parsed() {
        let t = parse_upstream("https://api.example.com/v1").unwrap();
        assert_eq!(
            (t.scheme.as_str(), t.host.as_str(), t.port),
            ("https", "api.example.com", 443)
        );
        let t = parse_upstream("http://localhost:8080").unwrap();
        assert_eq!(t.port, 8080);
        assert!(parse_upstream("ftp://x").is_err());
        assert!(parse_upstream("not a url").is_err());
    }
}
