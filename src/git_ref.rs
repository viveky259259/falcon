//! Checks for git revisions that come from users, CI inputs or MCP clients.
//!
//! A revision such as `--output=/tmp/x` would otherwise be read by git as an
//! option. Callers validate with [`validate`] and also pass
//! `--end-of-options` before the revision, so either guard alone is enough.

use anyhow::{bail, Result};

/// Return `rev` if it is safe to hand to git as a revision argument.
///
/// Rejects empty revisions, revisions starting with `-`, and revisions with
/// whitespace or control characters, none of which name a real git object.
pub fn validate(rev: &str) -> Result<&str> {
    if rev.is_empty() {
        bail!("git revision must not be empty");
    }
    if rev.starts_with('-') {
        bail!("git revision `{rev}` must not start with `-`");
    }
    if rev.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("git revision `{rev}` must not contain whitespace or control characters");
    }
    Ok(rev)
}

#[cfg(test)]
mod tests {
    use super::validate;

    #[test]
    fn ordinary_revisions_pass() {
        for rev in [
            "HEAD",
            "HEAD~1",
            "origin/main",
            "v0.7.0",
            "abc123f",
            "feature/x-y",
            "main@{1}",
        ] {
            assert_eq!(validate(rev).unwrap(), rev);
        }
    }

    #[test]
    fn option_like_revisions_are_rejected() {
        for rev in ["-p", "--output=/tmp/pwned", "--upload-pack=touch x", "-"] {
            assert!(validate(rev).is_err(), "{rev}");
        }
    }

    #[test]
    fn empty_and_whitespace_revisions_are_rejected() {
        for rev in ["", "main HEAD", "main\n--output=x", "a\tb", "x\u{0}y"] {
            assert!(validate(rev).is_err(), "{rev:?}");
        }
    }
}
