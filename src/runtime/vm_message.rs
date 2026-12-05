//! Reading JSON messages from the Dart VM service.
//!
//! `serde_json` refuses input nested more than 128 levels deep. Flutter
//! inspector replies nest two JSON levels per widget (`children` array, then
//! the child object), so the widget tree of an ordinary app passes that limit:
//! the Riverpod todos example's summary tree is 180 levels deep. A reply that
//! fails to parse can't be matched to its request, so the caller used to wait
//! for an answer that had already arrived. Messages are therefore parsed with
//! a higher, explicit limit.

use serde::Deserialize;
use serde_json::Value;

/// Deepest JSON nesting Falcon reads from the VM service: a widget tree about
/// 500 widgets deep. The parsed value is dropped recursively wherever the
/// caller lets it go, and a debug build can drop about 3,000 levels on a
/// 2 MiB thread stack (the size of tokio's worker threads), so this keeps a
/// wide margin.
pub const MAX_MESSAGE_DEPTH: usize = 1_024;

/// Nesting `serde_json` parses on its own, on the caller's stack.
const SERDE_DEFAULT_DEPTH: usize = 128;

/// Stack for parsing a message deeper than [`SERDE_DEFAULT_DEPTH`]. The parser
/// recurses once per level and needs a few KiB per level in a debug build.
const DEEP_PARSE_STACK: usize = 32 << 20;

/// Parse one VM service message. Fails on text that is not JSON, or that nests
/// more than [`MAX_MESSAGE_DEPTH`] levels.
pub fn parse(message: &str) -> Result<Value, String> {
    let depth = json_depth(message);
    if depth > MAX_MESSAGE_DEPTH {
        return Err(format!(
            "a {}-byte message nests {depth} levels deep, more than the {MAX_MESSAGE_DEPTH} Falcon reads",
            message.len()
        ));
    }
    let parsed = if depth <= SERDE_DEFAULT_DEPTH {
        serde_json::from_str(message).map_err(|err| err.to_string())
    } else {
        parse_deep(message)
    };
    parsed.map_err(|err| format!("a {}-byte message is not valid JSON: {err}", message.len()))
}

/// Parse without `serde_json`'s depth limit, on a thread with a stack large
/// enough for [`MAX_MESSAGE_DEPTH`] levels.
fn parse_deep(message: &str) -> Result<Value, String> {
    std::thread::scope(|scope| {
        let parser = std::thread::Builder::new()
            .name("falcon-vm-json".into())
            .stack_size(DEEP_PARSE_STACK)
            .spawn_scoped(scope, || {
                let mut deserializer = serde_json::Deserializer::from_str(message);
                deserializer.disable_recursion_limit();
                let value = Value::deserialize(&mut deserializer)?;
                deserializer.end()?;
                Ok::<_, serde_json::Error>(value)
            })
            .map_err(|err| format!("could not start a parser thread: {err}"))?;
        parser
            .join()
            .map_err(|_| "the parser thread panicked".to_string())?
            .map_err(|err| err.to_string())
    })
}

/// Deepest nesting of objects and arrays in `text`, ignoring brackets inside
/// strings. Iterative, so it can't overflow the stack on hostile input.
fn json_depth(text: &str) -> usize {
    let (mut depth, mut deepest) = (0usize, 0usize);
    let (mut in_string, mut escaped) = (false, false);
    for byte in text.bytes() {
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A widget-tree-shaped reply two JSON levels per widget, `levels` deep.
    fn nested_tree(levels: usize) -> String {
        let widgets = levels / 2;
        let mut text = String::new();
        for i in 0..widgets {
            text.push_str(&format!(r#"{{"type":"W{i}","children":["#));
        }
        for _ in 0..widgets {
            text.push_str("]}");
        }
        text
    }

    #[test]
    fn depth_counts_objects_and_arrays_but_not_strings() {
        assert_eq!(json_depth("1"), 0);
        assert_eq!(json_depth(r#"{"a":[1,{"b":2}]}"#), 3);
        assert_eq!(json_depth(r#"{"a":"[[[{{{"}"#), 1);
        assert_eq!(json_depth(r#"{"a":"\"[[[","b":[]}"#), 2);
        assert_eq!(json_depth(&nested_tree(180)), 180);
    }

    #[test]
    fn parses_shallow_messages() {
        let value = parse(r#"{"jsonrpc":"2.0","result":{"type":"Success"},"id":3}"#).unwrap();
        assert_eq!(value["id"], 3);
    }

    #[test]
    fn parses_trees_deeper_than_serde_json_default_limit() {
        // 180 levels, like the Riverpod todos example; serde_json stops at 128.
        let text = nested_tree(180);
        assert!(serde_json::from_str::<Value>(&text).is_err());
        let value = parse(&text).expect("a 180-level tree parses");
        assert_eq!(value["type"], "W0");
    }

    #[test]
    fn parses_and_drops_the_deepest_allowed_message_on_a_test_thread() {
        // Test threads have a 2 MiB stack, like tokio's worker threads; the
        // value is dropped here, on that stack.
        let value = parse(&nested_tree(MAX_MESSAGE_DEPTH)).unwrap();
        assert_eq!(value["type"], "W0");
        drop(value);
    }

    #[test]
    fn rejects_messages_nested_past_the_limit() {
        let err = parse(&nested_tree(MAX_MESSAGE_DEPTH + 2)).unwrap_err();
        assert!(err.contains("levels deep"), "{err}");
    }

    #[test]
    fn rejects_text_that_is_not_json() {
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"a":1} trailing"#).is_err());
        assert!(parse(&format!("{}x", nested_tree(200))).is_err());
    }
}
