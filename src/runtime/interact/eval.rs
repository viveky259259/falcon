//! Running steps in the app: installing Falcon's Dart helper and calling
//! its service extension.

use super::{dart, VmServiceClient, EVAL_LIBRARY};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::Duration;

/// The VM's expression compiler reads a single line; the expressions have
/// no line comments, so joining lines with spaces is safe.
pub(super) fn one_line(expression: &str) -> String {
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
