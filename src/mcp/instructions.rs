//! Server instructions sent in the MCP `initialize` result.
//!
//! Every protocol version Falcon negotiates (2024-11-05, 2025-03-26,
//! 2025-06-18) defines `InitializeResult.instructions?: string`, which clients
//! may show the agent once per session. Without it, agents tend to use only
//! the obvious subset of tools (run the app, tap, look), skip the analysis,
//! testing and measuring steps, and fall back to raw `flutter run`, adb or
//! simctl commands, losing Falcon's safety checks and compact output.
//! Compiled in; never fetched.

/// The workflow guide returned as `instructions` from `initialize`.
pub const SERVER_INSTRUCTIONS: &str = "\
Falcon checks Flutter/Dart code statically and drives the running app. Use it as a loop, \
not a one-off: each step below produces evidence the next one relies on. Prefer its tools \
to raw commands: they refuse unsafe actions, recover from errors and keep output short.

Before your first edit to any .dart file in a task, load the falcon-dev-loop skill \
(Skill tool; the name may be falcon:falcon-dev-loop) and follow it.

Falcon's skills hold the full workflow for each kind of task. Before starting one, load \
the matching skill with the Skill tool (its name may carry a `falcon:` prefix): reviewing \
changes, a diff or a PR -> falcon-review; writing or changing Flutter code -> \
falcon-dev-loop; running, trying or checking the app -> falcon-verify-app; jank, \
rebuilds, memory, network -> falcon-performance; installing or connecting Falcon -> \
falcon-setup. If no such skill is available, follow the steps below.

1. Before writing code
   - doctor {path}: confirm the Flutter toolchain works (call again with execute:true only \
when the user agrees to install).
   - conventions {path}: learn the project's state management, naming and structure, and match them.
   - preflight {path}: whether a device and the app are ready, and what to do next, without a screenshot.

2. After every edit
   - lint_file {file_path} on each file you changed, or lint_diff {path} for everything \
changed against a git ref (triage:true adds a verdict, must-fix bugs and checks by hand).
   - explain {rule} for any rule you think is wrong before you ignore it; say why in your report.
   - fix_safe {path} to preview mechanical fixes; apply the ones that are right, then lint again.

3. Before calling the code done
   - review {path} (preset ai-generated for generated code) for the whole project.
   - score {path} for the 0-100 quality score per dimension; report the number and the weakest dimension.

4. In the running app (iOS simulator UDIDs, Android emulator ids, macos and chrome all work as device)
   - run_app {path, device} once, not `flutter run` in a shell; it keeps one app alive for the \
other tools. permissions pre-grants camera, photos and similar prompts.
   - reload after each edit (full_restart:true for state changes) instead of pressing r or R. \
If reload says 0 libraries changed, read its hint: the edit may not have been picked up.
   - widget_tree to read the screen; it is far cheaper than a screenshot. interact to tap, type \
and scroll by key or text, not `adb shell input`; it refuses ambiguous matches and returns what \
changed (`changed` shows keyed text such as a display going 0 -> 15); pass screen:\"full\" only \
when you need every element. A sequence of taps fits one interact call with action:\"steps\"; \
run_flow runs a whole multi-step check with assertions and one report.
   - tree_diff, app_metrics (rebuilds, performance, ...) and journey record over a window: \
give them `steps` to perform the flow during it, since you can't act while the call runs.
   - logs {errors_only:true, since:<next_cursor>} after each flow. screenshot only to judge \
layout (images cost many tokens; its `note` says when the image is the Flutter surface only), \
with source=auto after an action that may open a system dialog; don't use adb, \
`xcrun simctl io screenshot` or `flutter screenshot`.
   - mock_api fakes backend responses (empty, huge, errors) without code changes. \
journey records a multi-screen flow as screenshots with heap and dropped frames.
   - app_metrics kind=rebuilds and kind=performance with the main flow as `steps`, to catch \
needless rebuilds and jank. app_metrics kind=memory gc:true before and after a flow tells a \
leak (heap stays up after GC) from garbage not yet collected.
   - generate_report writes an HTML record of the session; stop_app when finished.

5. Leave tests behind, not just a manual check
   - generate_tests {path, kind:unit|golden, write:true} for test scaffolding.
   - Write an integration test under integration_test/ for each user flow you checked by hand, \
then verify {path, target, device} to run it and keep pass/fail evidence.

Runtime tools are proven on macOS, the iOS simulator and an Android emulator, in debug \
builds; elsewhere, if a tool fails, say so and use the platform's own tooling.

A finished task reports: lint and review results (fixed vs. knowingly left, with reasons), \
the score, the flows checked and how (interact, run_flow, verify), errors seen in logs, and metrics.

Every call is recorded under <project>/.falcon-data/sessions/. run_app's `devtools` block says \
whether the app shows the Falcon tab of Flutter DevTools: give the user \
`devtools.falcon_tab_url` to watch the session live, or relay `devtools.hint` (adding \
falcon_cli changes their pubspec, so ask first). The page generate_report writes also \
records the whole run.";

#[cfg(test)]
mod tests {
    use super::*;

    /// Upper bound on the instructions, which clients put in the prompt.
    const MAX_WORDS: usize = 780;
    const MAX_CHARS: usize = 5300;

    #[test]
    fn instructions_stay_bounded() {
        let words = SERVER_INSTRUCTIONS.split_whitespace().count();
        assert!(words <= MAX_WORDS, "{words} words");
        assert!(
            SERVER_INSTRUCTIONS.len() <= MAX_CHARS,
            "{} chars",
            SERVER_INSTRUCTIONS.len()
        );
    }

    #[test]
    fn instructions_mention_every_tool() {
        for tool in crate::mcp::tools::list_tools() {
            let name = &tool.name;
            assert!(
                SERVER_INSTRUCTIONS.contains(name.as_str()),
                "server instructions never mention the `{name}` tool"
            );
        }
    }

    #[test]
    fn instructions_name_only_tools_that_exist() {
        // Words written like tool names (snake_case) must be real tools,
        // arguments or result fields, the integration_test directory or the
        // falcon_cli package.
        let known = [
            "full_restart",
            "errors_only",
            "next_cursor",
            "falcon_tab_url",
            "integration_test",
            "falcon_cli",
            "file_path",
        ];
        for word in SERVER_INSTRUCTIONS.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.contains('_') && !known.contains(&word) {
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
            assert!(SERVER_INSTRUCTIONS.contains(raw), "should mention {raw}");
        }
    }
}
