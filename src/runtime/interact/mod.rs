//! Drive a running Flutter app: describe the screen, tap, type, scroll, go
//! back and wait for widgets.
//!
//! Works on any debug-mode app reachable over the VM Service, with nothing
//! added to the app's code: the first step installs a small Dart helper in
//! the running app, and every step after that calls it (see [`dart`]). A finder that matches more than one widget is refused
//! with the candidates listed, unless the caller picks one with `index`.

pub mod dart;
mod select;

pub use select::{choose, label_changes, visible_only, Candidate};
use select::{describe_finder, hittable, labels, num, parse_candidates, records};

use super::connection::VmServiceClient;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Library whose scope the expressions are evaluated in.
const EVAL_LIBRARY: &str = "package:flutter/src/widgets/binding.dart";
/// How long to wait for the screen to stop changing after an action.
const SETTLE_MAX: Duration = Duration::from_millis(2500);
/// Two reads this far apart must agree for the screen to count as settled.
const SETTLE_POLL: Duration = Duration::from_millis(100);
/// How often, and for how long, to check for the frame an action caused.
const FRAME_POLL: Duration = Duration::from_millis(8);
const FRAME_WAIT_MAX: Duration = Duration::from_millis(500);
/// Pages to scroll in each direction while searching a lazy list.
const MAX_SEARCH_PAGES: usize = 40;
const LONG_PRESS: Duration = Duration::from_millis(700);
/// The most elements `widget_tree` lists; a tap by index reads as many, so
/// both number the screen the same way.
pub const ELEMENT_LIMIT: usize = 1000;

static NEXT_POINTER: AtomicU32 = AtomicU32::new(7_000);

fn next_pointer() -> u32 {
    NEXT_POINTER.fetch_add(1, Ordering::Relaxed)
}

/// How to pick a widget. Every field given must match.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finder {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_contains: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl Finder {
    pub fn is_empty(&self) -> bool {
        self == &Finder::default()
    }
}

/// One step to perform.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Describe {
        limit: usize,
    },
    Tap {
        finder: Finder,
        index: Option<usize>,
    },
    TapAt {
        x: f64,
        y: f64,
    },
    /// Tap or long press the element `widget_tree` lists at `index`.
    TapElement {
        index: usize,
        long: bool,
    },
    LongPress {
        finder: Finder,
        index: Option<usize>,
    },
    Type {
        finder: Finder,
        index: Option<usize>,
        text: String,
        submit: bool,
    },
    ScrollTo {
        finder: Finder,
        index: Option<usize>,
    },
    ScrollBy {
        within: Option<Finder>,
        dx: f64,
        dy: f64,
    },
    Back,
    Wait {
        finder: Finder,
        gone: bool,
        timeout: Duration,
    },
}

/// The VM's expression compiler reads a single line; the expressions have
/// no line comments, so joining lines with spaces is safe.
fn one_line(expression: &str) -> String {
    expression
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn explain_eval_error(e: anyhow::Error) -> anyhow::Error {
    let msg = e.to_string();
    if msg.contains("\"code\":113") {
        anyhow::anyhow!("The app could not compile the expression (needs a debug build): {msg}")
    } else {
        e.context("Expression evaluation failed (needs a debug build started by `flutter run`)")
    }
}

/// `(isolate id, library id)` of the last [`EVAL_LIBRARY`] lookup. The id
/// is stable for the life of an isolate; a hot restart makes a new isolate.
static LIBRARY_ID: Mutex<Option<(String, String)>> = Mutex::new(None);

/// The id of [`EVAL_LIBRARY`] in the client's isolate, looked up once.
async fn eval_library(client: &VmServiceClient) -> Result<String> {
    let cached = LIBRARY_ID.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((isolate, library)) = cached {
        if isolate == client.isolate_id {
            return Ok(library);
        }
    }
    let isolate = client.get_isolate().await?;
    let library = isolate["libraries"]
        .as_array()
        .and_then(|libs| {
            libs.iter()
                .find(|l| l["uri"].as_str() == Some(EVAL_LIBRARY))
                .and_then(|l| l["id"].as_str())
        })
        .context("Flutter widgets library not found; is this a Flutter app in debug mode?")?
        .to_string();
    *LIBRARY_ID.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((client.isolate_id.clone(), library.clone()));
    Ok(library)
}

/// Run one helper step (see [`dart`]) and return its string result, retrying
/// while the app is in the middle of a frame (see [`dart::BUSY`]).
pub async fn call(client: &VmServiceClient, params: dart::Params) -> Result<String> {
    for _ in 0..BUSY_RETRIES {
        let value = call_once(client, &params).await?;
        if value != dart::BUSY {
            return Ok(value);
        }
        tokio::time::sleep(BUSY_RETRY_DELAY).await;
    }
    bail!("The app stayed busy rendering frames; try again")
}

/// How often to retry a step that ran mid-frame, and how long to wait.
const BUSY_RETRIES: usize = 100;
const BUSY_RETRY_DELAY: Duration = Duration::from_millis(7);

/// Isolate the helper was last installed in. A hot restart makes a new
/// isolate, which needs the helper again.
static INSTALLED_IN: Mutex<Option<String>> = Mutex::new(None);

async fn call_once(client: &VmServiceClient, params: &dart::Params) -> Result<String> {
    let mut args = serde_json::Map::new();
    args.insert("isolateId".into(), json!(client.isolate_id));
    for (k, v) in params {
        args.insert(k.clone(), json!(v));
    }
    let mut reinstalled = false;
    loop {
        ensure_helper(client, reinstalled).await?;
        match client
            .call(dart::EXTENSION, Value::Object(args.clone()))
            .await
        {
            Ok(resp) => return Ok(resp["value"].as_str().unwrap_or_default().to_string()),
            // The extension is gone (say the isolate was replaced under the
            // same id): install the helper again, once.
            Err(e) if !reinstalled && e.to_string().contains("-32601") => reinstalled = true,
            Err(e) => {
                return Err(e.context("The app did not answer Falcon's interact helper"));
            }
        }
    }
}

/// Make sure the helper's extension is registered in the client's isolate.
/// Costs nothing once installed; another Falcon process may already have
/// installed it, which `extensionRPCs` shows.
async fn ensure_helper(client: &VmServiceClient, force: bool) -> Result<()> {
    let installed = INSTALLED_IN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if !force && installed.as_deref() == Some(client.isolate_id.as_str()) {
        return Ok(());
    }
    let isolate = client.get_isolate().await?;
    let registered = isolate["extensionRPCs"]
        .as_array()
        .is_some_and(|exts| exts.iter().any(|e| e.as_str() == Some(dart::EXTENSION)));
    if !registered || force {
        let ready = evaluate(client, &dart::install_expression()).await?;
        if ready != "READY" {
            bail!("Falcon's interact helper did not install in the app: {ready}");
        }
    }
    *INSTALLED_IN.lock().unwrap_or_else(|e| e.into_inner()) = Some(client.isolate_id.clone());
    Ok(())
}

/// Evaluate `expression` in [`EVAL_LIBRARY`] and return the string result.
/// Each evaluation compiles code the app keeps for the life of its isolate,
/// so this is only used to install the helper.
async fn evaluate(client: &VmServiceClient, expression: &str) -> Result<String> {
    let library = eval_library(client).await?;
    let resp = client
        .call(
            "evaluate",
            json!({
                "isolateId": client.isolate_id,
                "targetId": library,
                "expression": one_line(expression),
                "disableBreakpoints": true,
            }),
        )
        .await
        .map_err(explain_eval_error)?;
    if resp["type"].as_str().is_some_and(|t| t.ends_with("Error")) {
        bail!(
            "App threw while evaluating: {}",
            resp["message"].as_str().unwrap_or("unknown error")
        );
    }
    let mut value = resp["valueAsString"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if resp["valueAsStringIsTruncated"].as_bool() == Some(true) {
        if let (Some(id), Some(len)) = (resp["id"].as_str(), resp["length"].as_u64()) {
            let full = client
                .call(
                    "getObject",
                    json!({"isolateId": client.isolate_id, "objectId": id, "offset": 0, "count": len}),
                )
                .await?;
            if let Some(s) = full["valueAsString"].as_str() {
                value = s.to_string();
            }
        }
    }
    Ok(value)
}

/// What is on screen right now.
pub async fn describe(client: &VmServiceClient, limit: usize) -> Result<Value> {
    let recs = records(&call(client, dart::describe(limit)).await?)?;
    let head = &recs[0];
    let all: Vec<Candidate> = recs
        .iter()
        .skip(1)
        .map(|f| Candidate {
            index: 0,
            type_name: f.first().cloned().unwrap_or_default(),
            label: f.get(1).cloned().unwrap_or_default(),
            key: f.get(2).filter(|k| !k.is_empty()).cloned(),
            rect: [num(f, 3), num(f, 4), num(f, 5), num(f, 6)],
            hittable: hittable(f.get(7)),
        })
        .collect();
    let truncated = all.len() >= limit;
    let (elements, covered) = visible_only(all);
    Ok(json!({
        "screen": { "width": num(head, 1), "height": num(head, 2), "device_pixel_ratio": num(head, 3) },
        "coordinates": "logical pixels; rect is [left, top, width, height]; multiply by device_pixel_ratio for screenshot pixels",
        "elements": elements,
        "covered_count": covered,
        "truncated": truncated,
    }))
}

async fn find(client: &VmServiceClient, finder: &Finder, onscreen: bool) -> Result<Vec<Candidate>> {
    let raw = call(client, dart::find(finder, onscreen, None)).await?;
    Ok(parse_candidates(&records(&raw)?))
}

async fn act_on(
    client: &VmServiceClient,
    finder: &Finder,
    index: Option<usize>,
    onscreen: bool,
    action: &dart::Act,
) -> Result<(Candidate, Vec<String>)> {
    let mut cands = find(client, finder, onscreen).await?;
    if !onscreen {
        // An off-screen widget always fails the hit test; that doesn't mean
        // it is covered, so don't let `choose` refuse it for that.
        for c in &mut cands {
            c.hittable = None;
        }
    }
    let chosen = choose(&cands, index, finder)?;
    let raw = call(client, dart::find(finder, onscreen, Some((chosen, action)))).await?;
    let recs = records(&raw)?;
    Ok((cands[chosen].clone(), recs[0].clone()))
}

/// Run one action and report what it hit and what changed on screen.
pub async fn perform(client: &VmServiceClient, action: &Action) -> Result<Value> {
    if let Action::Describe { limit } = action {
        return describe(client, *limit).await;
    }
    if let Action::Wait {
        finder,
        gone,
        timeout,
    } = action
    {
        return wait(client, finder, *gone, *timeout).await;
    }
    let before = labels(&describe(client, 300).await?);
    let target = run_step(client, action).await?;
    let after_screen = settle(client).await?;
    let (appeared, disappeared) = label_changes(&before, &labels(&after_screen));
    Ok(json!({
        "done": true,
        "target": target,
        "appeared": appeared,
        "disappeared": disappeared,
        "screen_after": after_screen["elements"],
    }))
}

async fn run_step(client: &VmServiceClient, action: &Action) -> Result<Value> {
    let pid = next_pointer();
    let (cand, done) = match action {
        Action::Tap { finder, index } => {
            act_on(
                client,
                finder,
                *index,
                true,
                &dart::Act::Pointer {
                    pid,
                    down: true,
                    up: true,
                },
            )
            .await?
        }
        Action::LongPress { finder, index } => {
            let (cand, done) = act_on(
                client,
                finder,
                *index,
                true,
                &dart::Act::Pointer {
                    pid,
                    down: true,
                    up: false,
                },
            )
            .await?;
            tokio::time::sleep(LONG_PRESS).await;
            // Lift at the press position: the callback may have moved or
            // removed the widget, and the pointer must never stay down.
            let release = dart::pointer_at(pid, num(&done, 1), num(&done, 2), false, true);
            records(&call(client, release).await?)?;
            (cand, done)
        }
        Action::Type {
            finder,
            index,
            text,
            submit,
        } => {
            act_on(
                client,
                finder,
                *index,
                true,
                &dart::Act::Type {
                    pid,
                    text: text.clone(),
                    submit: *submit,
                },
            )
            .await?
        }
        Action::ScrollTo { finder, index } => {
            if find(client, finder, false).await?.is_empty() {
                search_by_paging(client, finder).await?;
            }
            act_on(client, finder, *index, false, &dart::Act::Show).await?
        }
        Action::TapAt { x, y } => {
            records(&call(client, dart::pointer_at(pid, *x, *y, true, true)).await?)?;
            return Ok(json!({ "position": [x, y] }));
        }
        Action::TapElement { index, long } => {
            let screen = describe(client, ELEMENT_LIMIT).await?;
            let (widget, [x, y]) = element_at(&screen, *index)?;
            records(&call(client, dart::pointer_at(pid, x, y, true, !*long)).await?)?;
            if *long {
                tokio::time::sleep(LONG_PRESS).await;
                records(&call(client, dart::pointer_at(pid, x, y, false, true)).await?)?;
            }
            return Ok(json!({ "widget": widget, "position": [x, y] }));
        }
        Action::ScrollBy { within, dx, dy } => {
            let recs =
                records(&call(client, dart::scroll_by(within.as_ref(), *dx, *dy, false)).await?)?;
            let f = &recs[0];
            return Ok(
                json!({ "scroll_offset_before": num(f, 1), "scroll_offset_after": num(f, 2) }),
            );
        }
        Action::Back => {
            records(&call(client, dart::back()).await?)?;
            return Ok(json!({ "action": "back" }));
        }
        Action::Describe { .. } | Action::Wait { .. } => unreachable!("handled in perform"),
    };
    Ok(json!({ "widget": cand, "position": [num(&done, 1), num(&done, 2)] }))
}

/// The element `widget_tree` numbers `index`, and the centre of its rect.
pub fn element_at(screen: &Value, index: usize) -> Result<(Value, [f64; 2])> {
    let elements = screen["elements"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let Some(element) = elements.get(index) else {
        bail!(
            "index {index} is out of range: `widget_tree` lists {} element(s) on screen",
            elements.len()
        );
    };
    let rect: Vec<f64> = element["rect"]
        .as_array()
        .map(|r| r.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let [left, top, width, height] = rect[..] else {
        bail!("element {index} has no position on screen, so it can't be tapped");
    };
    let centre = [left + width / 2.0, top + height / 2.0];
    Ok((element.clone(), centre))
}

/// Wait for the screen to settle after an action, up to [`SETTLE_MAX`], and
/// return the last read. First wait for the frame the action caused, so the
/// reads see its result; then until two reads [`SETTLE_POLL`] apart agree.
/// Reads include positions, so route transitions and other animations that
/// move or change widgets keep them apart; ink ripples don't. A result that
/// arrives later, such as a network reply, needs the `wait` action.
async fn settle(client: &VmServiceClient) -> Result<Value> {
    let started = Instant::now();
    wait_for_frame(client).await?;
    let mut last = describe(client, 300).await?;
    while started.elapsed() < SETTLE_MAX {
        tokio::time::sleep(SETTLE_POLL).await;
        let now = describe(client, 300).await?;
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
async fn wait_for_frame(client: &VmServiceClient) -> Result<()> {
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

/// Scroll page by page until `finder` matches a built widget: forward from
/// here to the end, then forward again from the top. Lazy lists only build
/// the rows near the viewport, so this is how far-away rows are found.
async fn search_by_paging(client: &VmServiceClient, finder: &Finder) -> Result<()> {
    for from_top in [false, true] {
        if from_top {
            call(client, dart::scroll_by(None, -1e9, -1e9, false)).await?;
        }
        for _ in 0..MAX_SEARCH_PAGES {
            let raw = call(client, dart::scroll_by(None, 0.8, 0.8, true)).await?;
            let moved = records(&raw)?
                .first()
                .map(|f| num(f, 1) != num(f, 2))
                .unwrap_or(false);
            tokio::time::sleep(Duration::from_millis(50)).await;
            if !find(client, finder, false).await?.is_empty() {
                return Ok(());
            }
            if !moved {
                break;
            }
        }
    }
    bail!(
        "No widget matches {}, even after scrolling through the list on screen",
        describe_finder(finder)
    )
}

async fn wait(
    client: &VmServiceClient,
    finder: &Finder,
    gone: bool,
    timeout: Duration,
) -> Result<Value> {
    let started = Instant::now();
    loop {
        let (cands, _) = visible_only(find(client, finder, true).await?);
        if cands.is_empty() == gone {
            return Ok(json!({
                "done": true,
                "waited_ms": started.elapsed().as_millis() as u64,
                "matches": cands,
            }));
        }
        if started.elapsed() >= timeout {
            bail!(
                "Timed out after {}ms waiting for {} to {}",
                timeout.as_millis(),
                describe_finder(finder),
                if gone { "disappear" } else { "appear" }
            );
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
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

    #[test]
    fn one_line_joins_and_trims() {
        assert_eq!(
            one_line("(() {\n  final a = 1;\n\n  return a;\n})()"),
            "(() { final a = 1; return a; })()"
        );
    }

    #[test]
    fn element_at_picks_the_numbered_element_and_its_centre() {
        let screen = json!({"elements": [
            {"index": 0, "type": "Text", "label": "Title", "rect": [0.0, 0.0, 100.0, 20.0]},
            {"index": 1, "type": "ElevatedButton", "label": "Save", "rect": [10.0, 40.0, 80.0, 30.0]},
        ]});
        let (widget, centre) = element_at(&screen, 1).unwrap();
        assert_eq!(widget["label"], "Save");
        assert_eq!(centre, [50.0, 55.0]);
        let err = element_at(&screen, 2).unwrap_err().to_string();
        assert!(
            err.contains("out of range") && err.contains("2 element(s)"),
            "{err}"
        );
    }

    #[test]
    fn element_at_refuses_an_element_without_a_rect() {
        let screen = json!({"elements": [{"index": 0, "type": "Text", "label": "Title"}]});
        let err = element_at(&screen, 0).unwrap_err().to_string();
        assert!(err.contains("no position"), "{err}");
    }

    #[test]
    fn finder_rejects_unknown_fields() {
        let err = serde_json::from_value::<Finder>(json!({"txt": "x"})).unwrap_err();
        assert!(err.to_string().contains("unknown field"));
    }
}
