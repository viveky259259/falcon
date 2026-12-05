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
}

/// Parse [`dart::frame_state`]'s `stamp scheduled`.
fn parse_frame_state(raw: &str) -> Option<FrameState> {
    let mut parts = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .split_whitespace();
    let stamp = parts.next()?.parse().ok()?;
    let scheduled = parts.next()?.parse().ok()?;
    Some(FrameState { stamp, scheduled })
}

/// Whether the app has drawn a frame since `before`, or has none to draw.
fn frame_done(before: FrameState, now: FrameState) -> bool {
    now.stamp != before.stamp || !now.scheduled
}

async fn frame_state(client: &VmServiceClient) -> Result<Option<FrameState>> {
    Ok(parse_frame_state(&call(client, dart::frame_state()).await?))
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

    fn frame_state_parses_the_stamp_and_whether_a_frame_is_pending() {
        assert_eq!(
            parse_frame_state("123456 true"),
            Some(FrameState {
                stamp: 123456,
                scheduled: true
            })
        );
        assert_eq!(
            parse_frame_state("'0 false'"),
            Some(FrameState {
                stamp: 0,
                scheduled: false
            })
        );
        assert_eq!(parse_frame_state("BUSY"), None);
        assert_eq!(parse_frame_state("12 maybe"), None);
        assert_eq!(parse_frame_state(""), None);
    }

    #[test]
    fn a_frame_is_done_once_a_new_one_is_drawn_or_none_is_pending() {
        let pending = FrameState {
            stamp: 10,
            scheduled: true,
        };
        // Same frame, another still pending: keep waiting.
        assert!(!frame_done(pending, pending));
        // A new frame started (and, between frames, finished).
        assert!(frame_done(
            pending,
            FrameState {
                stamp: 26,
                scheduled: true
            }
        ));
        // Nothing left to draw.
        assert!(frame_done(
            pending,
            FrameState {
                stamp: 10,
                scheduled: false
            }
        ));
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
    }
}
