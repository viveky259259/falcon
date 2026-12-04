//! The `instructions` string sent in the MCP `initialize` result.
//!
//! Every protocol version Falcon negotiates (2024-11-05, 2025-03-26,
//! 2025-06-18) defines `InitializeResult.instructions?: string`, which clients
//! may add to the model's system prompt. It tells an agent which Falcon tool
//! replaces which raw command, so it keeps Falcon's safety checks, error
//! recovery and compact output. Compiled in; never fetched.

/// Guidance for agents connected to `falcon-mcp`.
pub const INSTRUCTIONS: &str = "\
Falcon runs, reads and checks Flutter apps. Prefer its tools to raw commands: they refuse unsafe actions, recover from errors and keep output short.
- Run the app with run_app and stop_app, not `flutter run` in a shell. run_app keeps one app alive for the other tools; don't start a second.
- After editing Dart, call reload (full_restart for a hot restart) instead of pressing r or R. It reports compile errors.
- Call widget_tree to learn what is on screen: short text with positions. Call screenshot only to judge visuals; images cost many tokens. Don't use adb, `xcrun simctl io screenshot` or `flutter screenshot`.
- Use interact to tap, type, scroll or go back, not `adb shell input`. It refuses ambiguous matches and covered widgets instead of guessing.
- Read output with logs (errors_only; pass next_cursor as since) instead of tailing output.
- tree_diff, app_metrics and journey watch changes over time; verify runs an integration test as evidence.
- Use conventions and review rather than reading whole files or grepping.
- Before calling a change done, run lint_file on changed files or lint_diff, and fix what they report.
Loop: edit, lint_file, reload, check logs and widget_tree, interact through the flow, confirm, stop_app.
Runtime tools are tested only on macOS desktop and the iOS simulator. Android, physical devices, Windows, Linux and web are untested (screenshot can't capture web), and widget_tree and interact need a debug build. If a tool fails there, say so and use the platform's own tooling.";

#[cfg(test)]
mod tests {
    use super::*;

    /// Upper bound on the instructions, which clients put in every prompt.
    const MAX_WORDS: usize = 260;
    const MAX_CHARS: usize = 1700;

    #[test]
    fn instructions_stay_short() {
        let words = INSTRUCTIONS.split_whitespace().count();
        assert!(words <= MAX_WORDS, "{words} words");
        assert!(
            INSTRUCTIONS.len() <= MAX_CHARS,
            "{} chars",
            INSTRUCTIONS.len()
        );
    }

    #[test]
    fn instructions_name_every_runtime_tool() {
        for tool in crate::mcp::tools::CANONICAL_TOOLS
            .iter()
            .filter(|t| crate::mcp::tools::is_runtime_tool(t))
        {
            assert!(
                INSTRUCTIONS.contains(tool),
                "instructions should name {tool}"
            );
        }
    }

    #[test]
    fn instructions_name_only_tools_that_exist() {
        // Words written like tool names (snake_case) must be real tools or args.
        let args = ["full_restart", "errors_only", "next_cursor"];
        for word in INSTRUCTIONS.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.contains('_') && !args.contains(&word) {
                assert!(
                    crate::mcp::tools::CANONICAL_TOOLS.contains(&word),
                    "instructions mention unknown tool {word}"
                );
            }
        }
    }

    #[test]
    fn instructions_name_the_raw_commands_they_replace() {
        for raw in ["flutter run", "adb", "simctl", "flutter screenshot"] {
            assert!(INSTRUCTIONS.contains(raw), "should mention {raw}");
        }
    }
}
