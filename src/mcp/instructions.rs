//! Server instructions sent in the MCP `initialize` result.
//!
//! Clients show this text to the agent once per session. Without it, agents
//! tend to use only the obvious subset of tools (run the app, tap, look) and
//! skip the analysis, fixing, scoring, testing and measuring steps.

/// The workflow guide returned as `instructions` from `initialize`.
pub const SERVER_INSTRUCTIONS: &str = "\
Falcon checks Flutter/Dart code statically and drives the running app. Use it as a loop, \
not a one-off: each step below produces evidence the next one relies on.

1. Before writing code
   - doctor {path}: confirm the Flutter toolchain works (call again with execute:true only \
when the user agrees to install).
   - conventions {path}: learn the project's state management, naming and structure, and match them.

2. After every edit
   - lint_file {path:<file>} on each file you changed, or lint_diff {path} for everything \
changed against a git ref.
   - explain {rule} for any rule you think is wrong before you ignore it; say why in your report.
   - fix_safe {path} to preview mechanical fixes; apply the ones that are right, then lint again.

3. Before calling the code done
   - review {path} (preset ai-generated for generated code) for the whole project.
   - score {path} for the 0-100 quality score per dimension; report the number and the weakest dimension.

4. In the running app (iOS simulator UDIDs, Android emulator ids, macos and chrome all work as device)
   - run_app {path, device}, then reload after each edit (full_restart:true for state changes). \
A reload of 0 libraries means your edit was not picked up.
   - widget_tree to read the screen; interact to tap, type and scroll by key or text; \
tree_diff to see what one action changed.
   - logs {errors_only:true} after each flow; screenshot to look at layout.
   - app_metrics kind=rebuilds and kind=performance after the main flow, to catch \
needless rebuilds and jank.
   - journey to record a multi-screen flow as screenshots with heap and dropped-frame figures.
   - stop_app when finished.

5. Leave tests behind, not just a manual check
   - generate_tests {path, kind:unit|golden, write:true} for test scaffolding.
   - Write an integration test under integration_test/ for each user flow you checked by hand, \
then verify {path, target, device} to run it and keep pass/fail evidence.

A finished task reports: lint and review results (fixed vs. knowingly left, with reasons), \
the score, the flows checked and how (interact, verify), errors seen in logs, and metrics.

Every call is recorded under <project>/.falcon-data/sessions/ with its arguments, result, \
timing and screenshots. Tell the user they can watch it live in the Falcon tab of Flutter \
DevTools (with falcon_cli as a dev dependency) or review the whole run with \
`falcon x session report <project>`.";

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
