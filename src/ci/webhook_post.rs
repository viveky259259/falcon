//! Deliver a JSON webhook body with curl, safely.
//!
//! * The body goes to curl on stdin, never on its command line, so other local
//!   users cannot read it with `ps`.
//! * When `FALCON_WEBHOOK_SECRET` is set, the body is signed with HMAC-SHA256
//!   and sent as `X-Falcon-Signature-256: sha256=<hex>`, so receivers can
//!   verify it came from Falcon. The secret itself is never passed to curl.
//! * Only `http` and `https` URLs are accepted, redirects included, and HTTP
//!   error responses count as failures.

use anyhow::{bail, Context, Result};
use std::io::Write;
use std::process::{Command, Stdio};

/// Environment variable holding the shared secret used to sign webhook bodies.
pub const SECRET_ENV: &str = "FALCON_WEBHOOK_SECRET";
/// Header carrying `sha256=<hex HMAC-SHA256 of the body>` when a secret is set.
pub const SIGNATURE_HEADER: &str = "X-Falcon-Signature-256";

#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";
#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";

/// POST `body` as JSON to `url`, signing it with `FALCON_WEBHOOK_SECRET` if set.
pub fn post_json(url: &str, body: &str) -> Result<()> {
    let secret = std::env::var(SECRET_ENV).ok().filter(|s| !s.is_empty());
    post_json_with_secret(url, body, secret.as_deref())
}

/// POST `body` as JSON to `url`, signing it with `secret` when given.
pub fn post_json_with_secret(url: &str, body: &str, secret: Option<&str>) -> Result<()> {
    validate_url(url)?;
    let mut cmd = Command::new("curl");
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=http,https",
        "--proto-redir",
        "=http,https",
        "--max-time",
        "15",
        "--output",
        NULL_DEVICE,
        "--request",
        "POST",
        "--header",
        "Content-Type: application/json",
    ]);
    if let Some(secret) = secret {
        let signature = hmac_sha256_hex(secret.as_bytes(), body.as_bytes());
        cmd.args([
            "--header",
            &format!("{SIGNATURE_HEADER}: sha256={signature}"),
        ]);
    }
    cmd.args(["--data-binary", "@-", "--", url]);

    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to run curl for webhook")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(body.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!(
            "webhook to {} failed: {}",
            url,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Accept only `http://` and `https://` URLs without whitespace.
pub fn validate_url(url: &str) -> Result<()> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        bail!("webhook URL must start with https:// or http://: {url}");
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("webhook URL must not contain whitespace or control characters");
    }
    Ok(())
}

/// HMAC-SHA256 (RFC 2104) of `message` under `key`, as lowercase hex.
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    const BLOCK: usize = 64;
    let mut block_key = [0u8; BLOCK];
    if key.len() > BLOCK {
        block_key[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut inner_pad = [0x36u8; BLOCK];
    let mut outer_pad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        inner_pad[i] ^= block_key[i];
        outer_pad[i] ^= block_key[i];
    }
    let inner = Sha256::new()
        .chain_update(inner_pad)
        .chain_update(message)
        .finalize();
    let outer = Sha256::new()
        .chain_update(outer_pad)
        .chain_update(inner)
        .finalize();
    outer.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;

    #[test]
    fn hmac_matches_rfc_4231_test_case_2() {
        assert_eq!(
            hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn hmac_handles_keys_longer_than_a_block() {
        // RFC 4231 test case 6: a 131-byte key of 0xaa.
        let key = [0xaau8; 131];
        assert_eq!(
            hmac_sha256_hex(
                &key,
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            ),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn only_http_and_https_urls_are_accepted() {
        for ok in [
            "https://example.com/hook",
            "http://127.0.0.1:9/x",
            "HTTPS://Example.com",
        ] {
            assert!(validate_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "file:///etc/passwd",
            "-o/tmp/x",
            "ftp://x",
            "https://a b",
            "example.com",
        ] {
            assert!(validate_url(bad).is_err(), "{bad}");
        }
    }

    /// Serve one request, reply with `status`, and return (headers, body).
    fn one_shot_server(
        status: &'static str,
    ) -> (String, std::thread::JoinHandle<(String, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/hook", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut headers = String::new();
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                headers.push_str(&line);
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body).unwrap();
            let mut stream = reader.into_inner();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            (headers, String::from_utf8(body).unwrap())
        });
        (url, handle)
    }

    #[test]
    fn signed_body_is_delivered_over_stdin() {
        let (url, server) = one_shot_server("200 OK");
        let body = r#"{"event":"test","value":1}"#;
        post_json_with_secret(&url, body, Some("s3cr3t")).unwrap();
        let (headers, received) = server.join().unwrap();
        assert_eq!(received, body);
        let expected = format!(
            "{}: sha256={}",
            SIGNATURE_HEADER.to_ascii_lowercase(),
            hmac_sha256_hex(b"s3cr3t", body.as_bytes())
        );
        assert!(
            headers.to_ascii_lowercase().contains(&expected),
            "{headers}"
        );
    }

    #[test]
    fn unsigned_when_no_secret() {
        let (url, server) = one_shot_server("200 OK");
        post_json_with_secret(&url, "{}", None).unwrap();
        let (headers, _) = server.join().unwrap();
        assert!(!headers
            .to_ascii_lowercase()
            .contains("x-falcon-signature-256"));
    }

    #[test]
    fn http_errors_are_failures() {
        let (url, server) = one_shot_server("500 Internal Server Error");
        assert!(post_json_with_secret(&url, "{}", None).is_err());
        server.join().unwrap();
    }
}
