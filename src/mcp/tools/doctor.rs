//! The `doctor` tool and its trust gate.

use super::*;

/// The Trust gate's actual condition, factored out so it can be tested as a
/// pure truth table (see `remote_execute_refused_truth_table` below) rather
/// than only indirectly through `execute_doctor`'s early-return control
/// flow — a test that only ever supplies malformed args to `execute_doctor`
/// can pass whether this returns `true` unconditionally for `Trust::Remote`
/// or only when `execute` is also `true`, because a parse error short-circuits
/// before this is ever reached either way. Calling this directly closes that
/// gap.
pub(super) fn remote_execute_refused(execute: bool, trust: Trust) -> bool {
    execute && trust == Trust::Remote
}

/// The `doctor` MCP tool: diagnose by default, execute only when explicitly
/// asked and only when the transport is trusted to run installers.
///
/// The trust check runs before anything else touches the machine — parsing
/// `decisions`/`only` and building `DoctorOptions` never runs a fix, but
/// `crate::doctor::execute` shells out and downloads, so a `Remote` caller
/// must be refused before that path is ever reached, not partway through it.
pub(super) fn execute_doctor(args: &Value, trust: Trust) -> Result<Value, String> {
    let parsed: DoctorArgs =
        serde_json::from_value(args.clone()).map_err(|e| format!("invalid doctor args: {}", e))?;

    if remote_execute_refused(parsed.execute, trust) {
        return Err(
            "executing a fix is not permitted over this transport; run `falcon doctor --fix` \
             locally, or call this tool from the MCP stdio server"
                .to_string(),
        );
    }

    let opts = crate::doctor::DoctorOptions {
        root: PathBuf::from(&parsed.path),
        fix: parsed.execute,
        yes: true,
        dry_run: false,
        only: parsed.only.clone(),
        skip: vec![],
        channel: parsed.decisions.get("flutter.channel").cloned(),
        flutter_version: parsed.decisions.get("flutter.version").cloned(),
        dir: parsed.decisions.get("flutter.dir").map(PathBuf::from),
        json: false,
        // MCP stdio speaks JSON-RPC over stdout; any println! reached while
        // applying a fix would corrupt that stream. See `DoctorOptions::silent`.
        silent: true,
        // MCP has no CLI-level equivalent of --offline today; the manifest
        // fetch stays on for this transport.
        offline: false,
    };

    if !parsed.execute {
        let diagnosis = crate::doctor::diagnose(&opts).map_err(|e| e.to_string())?;
        return serde_json::to_value(&diagnosis).map_err(|e| e.to_string());
    }

    let report = crate::doctor::execute(&opts).map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}
