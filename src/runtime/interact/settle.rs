//! Waiting for the screen to settle after an action.

use super::{call, dart, VmServiceClient};
use anyhow::Result;
use serde_json::Value;
use std::time::{Duration, Instant};

/// How long to wait for the screen to stop changing after an action.
const SETTLE_MAX: Duration = Duration::from_millis(2500);
/// Two reads this far apart must agree for the screen to count as settled.
const SETTLE_POLL: Duration = Duration::from_millis(100);
/// How often, and for how long, to check for the frame an action caused.
const FRAME_POLL: Duration = Duration::from_millis(8);
const FRAME_WAIT_MAX: Duration = Duration::from_millis(500);

/// Wait for the screen to settle after an action, up to [`SETTLE_MAX`], and
/// return the last read. First wait for the frame the action caused, so the
/// reads see its result; then until two reads [`SETTLE_POLL`] apart agree.
/// Reads include positions, so route transitions and other animations that
/// move or change widgets keep them apart; ink ripples don't. A result that
/// arrives later, such as a network reply, needs the `wait` action.
pub(super) async fn settle(client: &VmServiceClient) -> Result<Value> {
    let started = Instant::now();
    wait_for_frame(client).await?;
    let mut last = super::describe(client, 300).await?;
    while started.elapsed() < SETTLE_MAX {
        tokio::time::sleep(SETTLE_POLL).await;
        let now = super::describe(client, 300).await?;
        let stable = now["elements"] == last["elements"];
        last = now;
        if stable {
            break;
        }
    }
    Ok(last)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameState {
    stamp: i64,
    scheduled: bool,
    /// `false` while the app's lifecycle stops it drawing (hidden, paused,
    /// or a window the OS isn't showing, such as behind a locked screen).
    enabled: bool,
}

/// Parse [`dart::frame_state`]'s `stamp scheduled enabled lifecycle`. The
/// lifecycle is returned separately; `enabled` defaults to true.
fn parse_frame_state(raw: &str) -> Option<(FrameState, Option<String>)> {
    let mut parts = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .split_whitespace();
    let stamp = parts.next()?.parse().ok()?;
    let scheduled = parts.next()?.parse().ok()?;
    let enabled = parts.next().and_then(|p| p.parse().ok()).unwrap_or(true);
    let lifecycle = parts.next().map(str::to_string);
    Some((
        FrameState {
            stamp,
            scheduled,
            enabled,
        },
        lifecycle,
    ))
}

/// Whether the app has drawn a frame since `before`, or has none to draw.
fn frame_done(before: FrameState, now: FrameState) -> bool {
    now.stamp != before.stamp || !now.scheduled
}

async fn frame_state(client: &VmServiceClient) -> Result<Option<FrameState>> {
    Ok(parse_frame_state(&call(client, dart::frame_state()).await?).map(|(f, _)| f))
}

/// A warning when the app is not drawing frames, so the screen just read may
/// be stale: taps still change state, but nothing rebuilds until it draws.
pub(super) async fn frames_warning(client: &VmServiceClient) -> Result<Option<String>> {
    let raw = call(client, dart::frame_state()).await?;
    Ok(match parse_frame_state(&raw) {
        Some((f, lifecycle)) if !f.enabled => Some(format!(
            "The app is not drawing frames (lifecycle: {}), so the screen may not show the result yet. Bring the app to the foreground (and unlock the screen) and read it again.",
            lifecycle.as_deref().unwrap_or("unknown")
        )),
        _ => None,
    })
}

/// Wait until the app has drawn a frame since this call, or has nothing left
/// to draw. Gives up after [`FRAME_WAIT_MAX`], since an app in the background
/// draws no frames, and leaves the rest to the reads in [`settle`].
pub(super) async fn wait_for_frame(client: &VmServiceClient) -> Result<()> {
    let Some(before) = frame_state(client).await? else {
        return Ok(());
    };
    if !before.scheduled {
        return Ok(());
    }
    let started = Instant::now();
    while started.elapsed() < FRAME_WAIT_MAX {
        tokio::time::sleep(FRAME_POLL).await;
        match frame_state(client).await? {
            Some(now) if !frame_done(before, now) => {}
            _ => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(stamp: i64, scheduled: bool) -> FrameState {
        FrameState {
            stamp,
            scheduled,
            enabled: true,
        }
    }

    #[test]
    fn frame_state_parses_the_stamp_and_whether_a_frame_is_pending() {
        assert_eq!(
            parse_frame_state("123456 true"),
            Some((state(123456, true), None))
        );
        assert_eq!(
            parse_frame_state("'0 false'"),
            Some((state(0, false), None))
        );
        assert_eq!(parse_frame_state("BUSY"), None);
        assert_eq!(parse_frame_state("12 maybe"), None);
        assert_eq!(parse_frame_state(""), None);
    }

    #[test]
    fn frame_state_reports_disabled_frames_and_the_lifecycle() {
        let (f, lifecycle) = parse_frame_state("0 false false hidden").unwrap();
        assert!(!f.enabled);
        assert_eq!(lifecycle.as_deref(), Some("hidden"));
        let (f, _) = parse_frame_state("99 true true resumed").unwrap();
        assert!(f.enabled);
    }

    #[test]
    fn a_frame_is_done_once_a_new_one_is_drawn_or_none_is_pending() {
        let pending = state(10, true);
        // Same frame, another still pending: keep waiting.
        assert!(!frame_done(pending, pending));
        // A new frame started (and, between frames, finished).
        assert!(frame_done(pending, state(26, true)));
        // Nothing left to draw.
        assert!(frame_done(pending, state(10, false)));
    }

    #[test]
    fn the_helper_reports_the_frame_clock() {
        assert_eq!(
            dart::frame_state(),
            vec![("op".to_string(), "frame".to_string())]
        );
        let helper = dart::install_expression();
        assert!(helper.contains("p['op'] == 'frame'"));
        assert!(helper.contains("currentSystemFrameTimeStamp.inMicroseconds"));
        assert!(helper.contains("hasScheduledFrame"));
        assert!(helper.contains("framesEnabled"));
    }
}
