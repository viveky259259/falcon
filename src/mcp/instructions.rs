//! Server instructions sent in the MCP `initialize` result.
//!
//! Clients show this text to the agent once per session. Without it, agents
//! tend to use only the obvious subset of tools (run the app, tap, look) and
//! skip the analysis, fixing, scoring, testing and measuring steps.

/// The workflow guide returned as `instructions` from `initialize`.
pub const SERVER_INSTRUCTIONS: &str = "\
Falcon checks Flutter/Dart code statically and drives the running app. Use it as a loop, \
not a one-off: each step below produces evidence the next one relies on.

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

2. After every edit
   - lint_file {file_path} on each file you changed, or lint_diff {path} for everything \
changed against a git ref (triage:true adds a verdict, must-fix bugs and checks by hand).
   - explain {rule} for any rule you think is wrong before you ignore it; say why in your report.
   - fix_safe {path} to preview mechanical fixes; apply the ones that are right, then lint again.

3. Before calling the code done
   - review {path} (preset ai-generated for generated code) for the whole project.
   - score {path} for the 0-100 quality score per dimension; report the number and the weakest dimension.

4. In the running app (iOS simulator UDIDs, Android emulator ids, macos and chrome all work as device)
   - run_app {path, device}, then reload after each edit (full_restart:true for state changes). \
If reload says 0 libraries changed, read its hint: the edit may not have been picked up.
   - widget_tree to read the screen; interact to tap, type and scroll by key or text. interact \
returns what changed (`changed` shows keyed text such as a display going 0 -> 15); pass \
screen:\"full\" only when you need every element. Run a whole flow in one call with \
action:\"steps\" and a list of steps.
   - tree_diff, app_metrics (rebuilds, performance, ...) and journey record over a window: \
give them `steps` to perform the flow during it, since you can't act while the call runs.
   - logs {errors_only:true} after each flow; screenshot to look at layout (its `note` says when \
the image is the Flutter surface only, without the status bar).
   - app_metrics kind=rebuilds and kind=performance with the main flow as `steps`, to catch \
needless rebuilds and jank. app_metrics kind=memory gc:true before and after a flow tells a \
leak (heap stays up after GC) from garbage not yet collected.
   - journey to record a multi-screen flow as screenshots with heap and dropped-frame figures.
   - stop_app when finished.

5. Leave tests behind, not just a manual check
   - generate_tests {path, kind:unit|golden, write:true} for test scaffolding.
   - Write an integration test under integration_test/ for each user flow you checked by hand, \
then verify {path, target, device} to run it and keep pass/fail evidence.

A finished task reports: lint and review results (fixed vs. knowingly left, with reasons), \
the score, the flows checked and how (interact, verify), errors seen in logs, and metrics.

Every call is recorded under <project>/.falcon-data/sessions/ with its arguments, result, \
timing and screenshots. run_app's `devtools` block says whether the app shows the Falcon tab \
of Flutter DevTools: give the user `devtools.falcon_tab_url` to watch the session live, or \
relay `devtools.hint` (adding falcon_cli changes their pubspec, so ask first). The whole run \
can also be reviewed with `falcon x session report <project>`.";

#[cfg(test)]
mod tests {
    use super::*;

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
}
