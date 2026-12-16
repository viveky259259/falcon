//! Which `Host` names the session server answers.
//!
//! Loopback names always. Others only when listed in `FALCON_SESSION_HOSTS`
//! (comma-separated), for a reverse proxy the user set up on purpose, such as
//! `tailscale serve` forwarding `https://<machine>.<tailnet>.ts.net` here.
//! The proxy keeps the original `Host`, so without the list it is refused as a
//! possible DNS-rebinding request.

use std::net::IpAddr;
use std::sync::OnceLock;

pub const ENV: &str = "FALCON_SESSION_HOSTS";

pub fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// `host` is a bare name (no port), as `server::host_name` returns it.
pub fn is_trusted_host(host: &str) -> bool {
    static EXTRA: OnceLock<Vec<String>> = OnceLock::new();
    let extra = EXTRA.get_or_init(|| parse(&std::env::var(ENV).unwrap_or_default()));
    is_trusted_in(host, extra)
}

fn is_trusted_in(host: &str, extra: &[String]) -> bool {
    is_loopback_host(host) || extra.iter().any(|h| h.eq_ignore_ascii_case(host))
}

/// Names from the list, without ports, trailing dots or empty entries.
fn parse(list: &str) -> Vec<String> {
    list.split(',')
        .map(|h| {
            h.trim()
                .split(':')
                .next()
                .unwrap_or("")
                .trim_end_matches('.')
        })
        .filter(|h| !h.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_is_always_trusted() {
        for host in ["localhost", "127.0.0.1", "[::1]", "LOCALHOST"] {
            assert!(is_trusted_in(host, &[]), "{host}");
        }
    }

    #[test]
    fn other_hosts_need_to_be_listed() {
        let listed = parse(" mac.tail1.ts.net. ,, other.test:9443 ");
        assert_eq!(listed, ["mac.tail1.ts.net", "other.test"]);
        assert!(is_trusted_in("MAC.tail1.ts.net", &listed));
        assert!(is_trusted_in("other.test", &listed));
        assert!(!is_trusted_in("evil.example", &listed));
        assert!(!is_trusted_in("mac.tail1.ts.net", &[]));
    }
}
