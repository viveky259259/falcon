//! The `interact` MCP tool: tap, type, scroll, go back and wait in the
//! running app. See `crate::runtime::interact` for how it works.

use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

use super::runtime_tools::{connect, refuse_remote, resolve_target, run_async, runtime_schema};
use super::tools::ToolDefinition;
use crate::doctor::Trust;
use crate::runtime::interact::{self, Action, Finder, ScreenDetail};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InteractArgs {
    #[serde(default)]
    attach: Option<String>,
    #[serde(default)]
    path: Option<String>,
    action: String,
    #[serde(default)]
    find: Option<Finder>,
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    submit: bool,
    #[serde(default)]
    x: Option<f64>,
    #[serde(default)]
    y: Option<f64>,
    #[serde(default)]
    dx: f64,
    #[serde(default)]
    dy: f64,
    #[serde(default)]
    within: Option<Finder>,
    #[serde(default)]
    gone: bool,
    #[serde(default = "default_timeout_ms")]
    timeout_ms: u64,
    #[serde(default)]
    screen: Option<String>,
    #[serde(default)]
    steps: Vec<InteractArgs>,
}

fn default_timeout_ms() -> u64 {
    5_000
}

pub const ACTIONS: &[&str] = &[
    "tap",
    "long_press",
    "type",
    "scroll",
    "back",
    "wait",
    "steps",
];

/// Most steps one `steps` call runs.
const MAX_STEPS: usize = 50;

fn finder_schema(description: &str) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": description,
        "properties": {
            "text": { "type": "string", "description": "Exact text of a Text widget or text field" },
            "text_contains": { "type": "string" },
            "key": { "type": "string", "description": "ValueKey value, e.g. 'login_button'" },
            "type": { "type": "string", "description": "Widget type, e.g. ElevatedButton" },
            "tooltip": { "type": "string", "description": "Tooltip message, e.g. 'Increment' on a FloatingActionButton" },
            "label": { "type": "string", "description": "Semantics label" }
        }
    })
}

pub fn definition() -> ToolDefinition {
    ToolDefinition {
        name: "interact".to_string(),
        description: "Use the running app like a person: tap, long_press, type into a field, scroll, go back, or wait for a widget. Find the widget with `find` (text, key, type, tooltip or label; all given fields must match). A find that matches several widgets is refused and lists them, so pick one with `index`; nothing is tapped on a guess. A find whose matches are all covered by another screen or dialog is refused too. `tap` and `long_press` also take `index` alone, meaning that element of `widget_tree`. Returns what it acted on, what appeared and disappeared, and the screen once it settles (page transitions finish first). A result that takes longer, like a network reply, may not be there yet: follow with `wait`. Returns what it acted on (`match_index` among the matches, `screen_index` in `widget_tree`, and its key), what appeared and disappeared, and `changed`: keyed widgets whose text changed, such as a display going from 0 to 15. Pass `screen: \"full\"` for every element on screen afterwards. `action: \"steps\"` runs a list of steps (each like a single call's arguments: tap, type, scroll, back, wait) in one call and settles once at the end, e.g. a sequence of taps. Needs a debug build.".to_string(),
        input_schema: runtime_schema(
            json!({
                "action": { "type": "string Use this instead of `adb shell input` or simctl.", "enum": ACTIONS, "description": "What to do" },
                "find": finder_schema("Which widget to act on (tap, long_press, type, scroll into view, wait)"),
                "index": { "type": "integer", "description": "With `find`: which match to use when it matches several. Without `find` (tap, long_press): the element `widget_tree` lists at this index" },
                "text": { "type": "string", "description": "Text to enter (type). Replaces the field's text." },
                "submit": { "type": "boolean", "default": false, "description": "Press done after typing" },
                "x": { "type": "number", "description": "Tap at this logical-pixel x instead of using find" },
                "y": { "type": "number", "description": "Tap at this logical-pixel y (with x)" },
                "dx": { "type": "number", "default": 0, "description": "Scroll by this many logical pixels (horizontal lists)" },
                "dy": { "type": "number", "default": 0, "description": "Scroll by this many logical pixels; positive scrolls forward" },
                "within": finder_schema("Scroll the list inside this widget instead of the first one on screen"),
                "gone": { "type": "boolean", "default": false, "description": "wait: wait for the widget to disappear instead" },
                "timeout_ms": { "type": "integer", "default": 5000, "description": "wait: how long to wait" },
                "screen": { "type": "string", "enum": ["changes", "full", "none"], "default": "changes", "description": "What to return about the screen afterwards: changes (appeared, disappeared, changed), full (also every element, as `screen_after`), or none" },
                "steps": {
                    "type": "array",
                    "maxItems": MAX_STEPS,
                    "description": "steps: the steps to run in order, each an object with `action` and that action's fields, e.g. [{\"action\": \"tap\", \"find\": {\"key\": \"btn_1\"}}, {\"action\": \"tap\", \"find\": {\"key\": \"btn_plus\"}}]",
                    "items": { "type": "object", "required": ["action"] }
                }
            }),
            &["action"],
        ),
    }
}

/// Build the action from the tool arguments.
fn to_action(a: &InteractArgs) -> Result<Action, String> {
    let finder = || -> Result<Finder, String> {
        a.find
            .clone()
            .filter(|f| !f.is_empty())
            .ok_or_else(|| format!("`{}` needs `find` with at least one field", a.action))
    };
    // `index` without `find` is a number from `widget_tree`.
    let no_find = a.find.as_ref().is_none_or(Finder::is_empty);
    if let (Some(index), true, None, None) = (a.index, no_find, a.x, a.y) {
        match a.action.as_str() {
            "tap" => return Ok(Action::TapElement { index, long: false }),
            "long_press" => return Ok(Action::TapElement { index, long: true }),
            _ => {}
        }
    }
    Ok(match a.action.as_str() {
        "tap" => match (a.x, a.y) {
            (Some(x), Some(y)) => Action::TapAt { x, y },
            (None, None) => Action::Tap {
                finder: finder()?,
                index: a.index,
            },
            _ => return Err("tap at a position needs both `x` and `y`".to_string()),
        },
        "long_press" => Action::LongPress {
            finder: finder()?,
            index: a.index,
        },
        "type" => Action::Type {
            finder: finder()?,
            index: a.index,
            text: a.text.clone().ok_or("`type` needs `text`")?,
            submit: a.submit,
        },
        "scroll" => match &a.find {
            Some(f) if !f.is_empty() => Action::ScrollTo {
                finder: f.clone(),
                index: a.index,
            },
            _ if a.dx != 0.0 || a.dy != 0.0 => Action::ScrollBy {
                within: a.within.clone().filter(|f| !f.is_empty()),
                dx: a.dx,
                dy: a.dy,
            },
            _ => return Err("`scroll` needs `find` (scroll it into view) or `dx`/`dy`".to_string()),
        },
        "back" => Action::Back,
        "wait" => Action::Wait {
            finder: finder()?,
            gone: a.gone,
            timeout: Duration::from_millis(a.timeout_ms.clamp(100, 60_000)),
        },
        "steps" => return Err("`steps` can't be used as a single step".to_string()),
        other => {
            return Err(format!(
                "Unknown action '{other}': use one of {}",
                ACTIONS.join(", ")
            ))
        }
    })
}

/// The actions of a `steps` call. Each step is a single action: no nested
/// `steps`, and no `attach`, `path` or `screen` of its own.
fn to_steps(a: &InteractArgs) -> Result<Vec<Action>, String> {
    steps_to_actions(&a.steps)
}

fn steps_to_actions(steps: &[InteractArgs]) -> Result<Vec<Action>, String> {
    if steps.is_empty() {
        return Err("`steps` needs a non-empty `steps` list".to_string());
    }
    if steps.len() > MAX_STEPS {
        return Err(format!("`steps` runs at most {MAX_STEPS} steps per call"));
    }
    steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            if step.action == "steps" || !step.steps.is_empty() {
                return Err(format!("step {i}: steps can't be nested"));
            }
            if step.attach.is_some() || step.path.is_some() || step.screen.is_some() {
                return Err(format!(
                    "step {i}: `attach`, `path` and `screen` go on the call, not on a step"
                ));
            }
            to_action(step).map_err(|e| format!("step {i}: {e}"))
        })
        .collect()
}

/// Parse a `steps` list given to another tool (`tree_diff`, `app_metrics`,
/// `journey`), with the same rules as `interact`'s own `steps`.
pub fn parse_steps(steps: &[Value]) -> Result<Vec<Action>, String> {
    let args: Vec<InteractArgs> = steps
        .iter()
        .enumerate()
        .map(|(i, v)| serde_json::from_value(v.clone()).map_err(|e| format!("step {i}: {e}")))
        .collect::<Result<_, _>>()?;
    steps_to_actions(&args)
}

/// JSON schema for a `steps` list on tools that record over a window.
pub fn steps_schema(when: &str) -> Value {
    json!({
        "type": "array",
        "maxItems": MAX_STEPS,
        "description": format!("Steps to perform in the app {when}, each like an `interact` call's arguments, e.g. [{{\"action\": \"tap\", \"find\": {{\"key\": \"btn_1\"}}}}]. For clients that make one call at a time and so can't act during the window themselves. What they did is returned as `acted`."),
        "items": { "type": "object", "required": ["action"] }
    })
}

pub fn execute(args: &Value, trust: Trust) -> Result<Value, String> {
    refuse_remote(trust, "interact")?;
    let a: InteractArgs = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid interact arguments: {}", e))?;
    let detail = match a.screen.as_deref() {
        None => ScreenDetail::default(),
        Some(s) => ScreenDetail::parse(s)
            .ok_or_else(|| format!("Unknown screen '{s}': use changes, full or none"))?,
    };
    let (actions, batch) = if a.action == "steps" {
        (to_steps(&a)?, true)
    } else if !a.steps.is_empty() {
        return Err("`steps` is only used with `action: \"steps\"`".to_string());
    } else {
        (vec![to_action(&a)?], false)
    };
    let (uri, _) = resolve_target(a.attach.as_deref(), a.path.as_deref())?;
    let waits: u64 = std::iter::once(&a)
        .chain(&a.steps)
        .map(|s| s.timeout_ms / 1000)
        .sum();
    let deadline = 30 + 5 * actions.len() as u64 + waits;
    run_async("interact", deadline, async {
        let client = connect(&uri).await?;
        if batch {
            interact::perform_steps(&client, &actions, detail).await
        } else {
            interact::perform(&client, &actions[0], detail).await
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(v: Value) -> Result<Action, String> {
        to_action(&serde_json::from_value(v).unwrap())
    }

    #[test]
    fn builds_actions() {
        assert!(matches!(
            action(json!({"action": "tap", "find": {"tooltip": "Increment"}})).unwrap(),
            Action::Tap { .. }
        ));
        assert_eq!(
            action(json!({"action": "tap", "x": 10.0, "y": 20.0})).unwrap(),
            Action::TapAt { x: 10.0, y: 20.0 }
        );
        assert!(matches!(
            action(json!({"action": "scroll", "dy": 300})).unwrap(),
            Action::ScrollBy { .. }
        ));
        assert!(matches!(
            action(json!({"action": "scroll", "find": {"text": "Item 40"}})).unwrap(),
            Action::ScrollTo { .. }
        ));
        assert_eq!(action(json!({"action": "back"})).unwrap(), Action::Back);
    }

    #[test]
    fn index_alone_means_a_widget_tree_element() {
        assert_eq!(
            action(json!({"action": "tap", "index": 3})).unwrap(),
            Action::TapElement {
                index: 3,
                long: false
            }
        );
        assert_eq!(
            action(json!({"action": "tap", "index": 0, "find": {}})).unwrap(),
            Action::TapElement {
                index: 0,
                long: false
            }
        );
        assert_eq!(
            action(json!({"action": "long_press", "index": 2})).unwrap(),
            Action::TapElement {
                index: 2,
                long: true
            }
        );
        // With `find`, `index` still picks among the matches.
        assert!(matches!(
            action(json!({"action": "tap", "index": 1, "find": {"type": "IconButton"}})).unwrap(),
            Action::Tap { index: Some(1), .. }
        ));
        // `type` needs a text field, so it still asks for `find`.
        assert!(action(json!({"action": "type", "index": 1, "text": "a"}))
            .unwrap_err()
            .contains("find"));
    }

    #[test]
    fn rejects_incomplete_actions() {
        assert!(action(json!({"action": "tap"}))
            .unwrap_err()
            .contains("find"));
        assert!(action(json!({"action": "tap", "find": {}}))
            .unwrap_err()
            .contains("find"));
        assert!(action(json!({"action": "tap", "x": 1.0}))
            .unwrap_err()
            .contains("both"));
        assert!(action(json!({"action": "type", "find": {"key": "email"}}))
            .unwrap_err()
            .contains("text"));
        assert!(action(json!({"action": "scroll"}))
            .unwrap_err()
            .contains("dx"));
        assert!(action(json!({"action": "fly"}))
            .unwrap_err()
            .contains("Unknown action"));
    }

    #[test]
    fn builds_step_lists() {
        let a: InteractArgs = serde_json::from_value(json!({"action": "steps", "steps": [
            {"action": "tap", "find": {"key": "btn_1"}},
            {"action": "wait", "find": {"text": "1"}},
            {"action": "back"}
        ]}))
        .unwrap();
        let steps = to_steps(&a).unwrap();
        assert_eq!(steps.len(), 3);
        assert!(matches!(steps[1], Action::Wait { .. }));
        let err = |v: Value| to_steps(&serde_json::from_value(v).unwrap()).unwrap_err();
        assert!(err(json!({"action": "steps"})).contains("non-empty"));
        assert!(
            err(json!({"action": "steps", "steps": [{"action": "tap"}]})).starts_with("step 0:")
        );
        assert!(err(json!({"action": "steps", "steps": [{"action": "steps", "steps": [{"action": "back"}]}]}))
            .contains("nested"));
        assert!(
            err(json!({"action": "steps", "steps": [{"action": "back", "screen": "full"}]}))
                .contains("on the call")
        );
    }

    #[test]
    fn rejects_bad_screen_and_stray_steps() {
        let err = execute(&json!({"action": "back", "screen": "all"}), Trust::Local).unwrap_err();
        assert!(err.contains("Unknown screen"), "{err}");
        let err = execute(
            &json!({"action": "back", "steps": [{"action": "back"}]}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("only used with"), "{err}");
    }

    #[test]
    fn rejects_unknown_fields_and_remote() {
        let err = execute(&json!({"action": "back", "force": true}), Trust::Local).unwrap_err();
        assert!(err.contains("unknown field"), "{}", err);
        let err = execute(
            &json!({"action": "back", "find": {"txt": "a"}}),
            Trust::Local,
        )
        .unwrap_err();
        assert!(err.contains("unknown field"), "{}", err);
        let err = execute(&json!({"action": "back"}), Trust::Remote).unwrap_err();
        assert!(err.contains("not permitted"), "{}", err);
    }
}
