//! The Dart helper installed inside the running app to find and drive widgets,
//! and the parameters each step sends it.
//!
//! The helper is evaluated once per isolate (see [`install_expression`]). It
//! registers the service extension [`EXTENSION`]; every later step is a call
//! to that extension with string parameters, so nothing is compiled per step.
//! Evaluating a fresh expression for every step made the VM compile and keep
//! new code each time: about 0.3 MB per tap, which looked like a leak in the
//! app being measured.
//!
//! The helper runs in the scope of `package:flutter/src/widgets/binding.dart`,
//! whose imports put the widget, rendering, gesture and services libraries in
//! scope. Results come back as one string: records separated by `\x1e`,
//! fields by `\x1f`.

use super::Finder;

pub const FIELD_SEP: char = '\u{1f}';
/// Result of a step that ran while the app was mid-frame.
pub const BUSY: &str = "BUSY";
pub const RECORD_SEP: char = '\u{1e}';

/// The service extension the helper registers. Bump the version whenever
/// [`HELPER`] changes: an app keeps the first helper registered under a name
/// for the life of its isolate, so a newer Falcon must not reuse an old name.
pub const EXTENSION: &str = "ext.flutter.falconInteractV4";
const EXTENSION_NAME: &str = "falconInteractV4";

/// Parameters for one call to [`EXTENSION`]. Service extension parameters
/// are strings.
pub type Params = Vec<(String, String)>;

fn param(k: &str, v: impl ToString) -> (String, String) {
    (k.to_string(), v.to_string())
}

fn flag(b: bool) -> &'static str {
    if b {
        "1"
    } else {
        "0"
    }
}

/// The helper. `run(p)` performs one step described by the parameters `p`.
///
/// Flutter's `registerServiceExtension` runs the callback on the outer event
/// loop, never in the middle of a frame; `run` still returns `BUSY` if it
/// finds layout or paint in progress, and the caller retries.
///
/// Pointer, text and scroll events are delivered by a stream that calls the
/// app's handler itself, after `run` returns. No closure written here is on
/// the stack while the app's handlers run: Flutter's error reporting can't
/// parse an evaluator frame, so an exception thrown by a handler (an
/// `onPressed` that throws, say) would be replaced in the log by a
/// `stack_frame.dart` assertion.
///
/// The VM's expression compiler reads a single line, so `helper.dart` has
/// no line comments, and it is one expression rather than a Dart library.
const HELPER: &str = include_str!("helper.dart");

/// The expression that installs the helper. Evaluate it once per isolate.
pub fn install_expression() -> String {
    HELPER.replace("EXTENSION_NAME", EXTENSION_NAME)
}

/// Add `finder`'s fields to `params` under `prefix` (`f_` for the widget to
/// act on, `w_` for a scroll's `within`).
fn finder_params(params: &mut Params, finder: &Finder, prefix: &str) {
    let fields = [
        ("text", &finder.text),
        ("text_contains", &finder.text_contains),
        ("key", &finder.key),
        ("type", &finder.type_name),
        ("tooltip", &finder.tooltip),
        ("label", &finder.label),
    ];
    for (name, value) in fields {
        if let Some(v) = value {
            params.push(param(&format!("{prefix}{name}"), v));
        }
    }
}

/// What to do to the chosen match in [`find`].
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Pointer down and/or up at the match, with pointer id `pid`.
    Pointer { pid: u32, down: bool, up: bool },
    /// Focus the text field at the match and replace its text.
    Type {
        pid: u32,
        text: String,
        submit: bool,
    },
    /// Scroll the match into view.
    Show,
}

/// Describe what is on screen: text, buttons, fields and controls, outermost
/// first. First record is `SCREEN, width, height, dpr`; then one record per
/// element: `type, label, key, x, y, w, h, hittable`.
pub fn describe(limit: usize) -> Params {
    vec![param("op", "describe"), param("limit", limit)]
}

/// Find widgets matching `finder`, outermost match only. Returns `OK` then one
/// record per candidate: `type, label, x, y, w, h, hittable, key`. A candidate is
/// hittable when a pointer at its centre or one of four inner points reaches
/// it (overlays often cover only the centre). With `act`, performs it on the
/// candidate at that index instead and returns `DONE, x, y`.
pub fn find(finder: &Finder, onscreen_only: bool, act: Option<(usize, &Act)>) -> Params {
    let mut p = vec![param("op", "find"), param("onscreen", flag(onscreen_only))];
    finder_params(&mut p, finder, "f_");
    if let Some((index, act)) = act {
        p.push(param("act_index", index));
        match act {
            Act::Pointer { pid, down, up } => {
                p.extend([
                    param("act", "pointer"),
                    param("pid", pid),
                    param("down", flag(*down)),
                    param("up", flag(*up)),
                ]);
            }
            Act::Type { pid, text, submit } => {
                p.extend([
                    param("act", "type"),
                    param("pid", pid),
                    param("text", text),
                    param("submit", flag(*submit)),
                ]);
            }
            Act::Show => p.push(param("act", "show")),
        }
    }
    p
}

/// Pointer down and/or up at a raw logical-pixel position.
pub fn pointer_at(pid: u32, x: f64, y: f64, down: bool, up: bool) -> Params {
    vec![
        param("op", "pointer_at"),
        param("pid", pid),
        param("x", x),
        param("y", y),
        param("down", flag(down)),
        param("up", flag(up)),
    ]
}

/// Scroll the first on-screen `Scrollable` that can scroll (inside `within`,
/// or anywhere) along its axis by `dx`/`dy` logical pixels, or by that many
/// viewport heights when `pages` is set. Returns `DONE, before, after`.
pub fn scroll_by(within: Option<&Finder>, dx: f64, dy: f64, pages: bool) -> Params {
    let mut p = vec![
        param("op", "scroll_by"),
        param("dx", dx),
        param("dy", dy),
        param("pages", flag(pages)),
        param("within", flag(within.is_some())),
    ];
    if let Some(f) = within {
        finder_params(&mut p, f, "w_");
    }
    p
}

/// Pop the current route, like the system back button.
pub fn back() -> Params {
    vec![param("op", "back")]
}

/// The current route of every navigator on screen, outermost first:
/// `ROUTE` then one name per navigator whose top route is current. A route
/// pushed without a name reads `(unnamed MaterialPageRoute)`. Routers that
/// do not build their screens as `ModalRoute`s list nothing.
pub fn route() -> Params {
    vec![param("op", "route")]
}

/// The frame clock, as `stamp scheduled enabled lifecycle`: the start time of the latest frame
/// in microseconds, and whether another frame is pending. Steps run between
/// frames, never during one, so a changed stamp means a whole new frame has
/// been built, laid out and painted.
pub fn frame_state() -> Params {
    vec![param("op", "frame")]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(p: &'a Params, k: &str) -> Option<&'a str> {
        p.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn finder_fields_are_sent_under_their_prefix() {
        let f = Finder {
            text: Some("it's $5".into()),
            type_name: Some("ElevatedButton".into()),
            ..Finder::default()
        };
        let p = find(&f, true, None);
        assert_eq!(get(&p, "f_text"), Some("it's $5"));
        assert_eq!(get(&p, "f_type"), Some("ElevatedButton"));
        assert_eq!(get(&p, "f_key"), None);
        assert_eq!(get(&p, "onscreen"), Some("1"));
        assert_eq!(get(&p, "act"), None);
        let s = scroll_by(Some(&f), 0.0, 300.0, false);
        assert_eq!(get(&s, "w_text"), Some("it's $5"));
        assert_eq!(get(&s, "within"), Some("1"));
    }

    #[test]
    fn find_only_acts_with_an_index() {
        let f = Finder {
            tooltip: Some("Increment".into()),
            ..Finder::default()
        };
        let tap = Act::Pointer {
            pid: 7,
            down: true,
            up: true,
        };
        let p = find(&f, true, Some((2, &tap)));
        assert_eq!(get(&p, "act"), Some("pointer"));
        assert_eq!(get(&p, "act_index"), Some("2"));
        assert_eq!(get(&p, "pid"), Some("7"));
        let typing = Act::Type {
            pid: 8,
            text: "hello".into(),
            submit: true,
        };
        let p = find(&f, true, Some((0, &typing)));
        assert_eq!(get(&p, "text"), Some("hello"));
        assert_eq!(get(&p, "submit"), Some("1"));
    }

    #[test]
    fn helper_registers_the_versioned_extension() {
        let helper = install_expression();
        assert!(EXTENSION.ends_with(EXTENSION_NAME));
        assert!(helper.contains(&format!("name: '{EXTENSION_NAME}'")));
        assert!(!helper.contains("EXTENSION_NAME"));
    }

    /// The VM's expression compiler reads one line, so the helper is joined
    /// with spaces; a `//` comment would swallow the rest of it.
    #[test]
    fn helper_has_no_line_comments() {
        for line in HELPER.lines() {
            let code = line.trim_start();
            assert!(!code.starts_with("//"), "line comment in helper: {line}");
        }
    }

    /// A closure written in the helper shows up in stack traces as
    /// `Eval.<anonymous closure> ()`, which Flutter's error reporting can't
    /// parse; a handler that throws under one loses its real exception.
    #[test]
    fn app_handlers_never_run_under_a_helper_closure() {
        assert!(!HELPER.contains("Timer.run(()"));
        for call in [
            "handlePointerEvent(",
            "updateEditingValue(",
            "performAction(",
            "jumpTo(",
            "handlePopRoute(",
            "showOnScreen(",
        ] {
            assert!(
                !HELPER.contains(call),
                "`{call}` is called from a closure in the helper"
            );
        }
        assert!(
            HELPER.contains(".listen(GestureBinding.instance.handlePointerEvent, onDone: then)")
        );
        assert!(HELPER.contains(".listen(st.updateEditingValue, onDone: done)"));
    }
}
