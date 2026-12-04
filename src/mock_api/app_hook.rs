//! Hooking a running app to a mock server and unhooking it again, including
//! the Android `adb reverse` port mapping.

use anyhow::Result;
use serde::Serialize;

use super::inject;
use crate::runtime::connection::VmServiceClient;

/// A hooked app, and what must be undone to unhook it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AppHook {
    pub vm_service_uri: String,
    /// `Platform.operatingSystem` reported by the app.
    pub os: String,
    /// The mock server address as the app dials it.
    pub address: String,
    pub patched_clients: usize,
    /// Set when an `adb reverse` mapping was added: the device serial, if known.
    #[serde(skip)]
    pub adb_reverse: Option<Option<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// What unhooking did.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Unhooked {
    pub override_restored: bool,
    pub clients_restored: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Point the app at `uri` to the mock server on `port` of this machine.
/// `device` is the flutter device id (an adb serial on Android), if known.
pub async fn hook_app(uri: &str, port: u16, device: Option<&str>) -> Result<AppHook> {
    let client = VmServiceClient::connect(uri).await?;
    let probe = inject::probe(&client).await?;
    let mut notes = Vec::new();
    let mut adb = None;
    let address = match probe.os.as_str() {
        "android" => match inject::adb_reverse(device, port, false) {
            Ok(()) => {
                adb = Some(device.map(str::to_string));
                format!("127.0.0.1:{port}")
            }
            Err(e) => {
                notes.push(format!(
                    "{e:#}; using 10.0.2.2, the Android emulator's alias for this machine, \
                     which a physical device cannot reach"
                ));
                format!("10.0.2.2:{port}")
            }
        },
        os => {
            if os == "ios" {
                notes.push(
                    "works on the iOS simulator, which shares this machine's network; a \
                     physical iPhone cannot reach this machine's loopback address"
                        .to_string(),
                );
            }
            format!("127.0.0.1:{port}")
        }
    };
    let patched = match inject::install(&client, &address).await {
        Ok(n) => n,
        Err(e) => {
            if let Some(serial) = &adb {
                let _ = inject::adb_reverse(serial.as_deref(), port, true);
            }
            return Err(e);
        }
    };
    Ok(AppHook {
        vm_service_uri: uri.to_string(),
        os: probe.os,
        address,
        patched_clients: patched,
        adb_reverse: adb,
        notes,
    })
}

/// Undo [`hook_app`]. Best effort: every step is tried and failures are
/// reported as warnings. If the app cannot be reached it is already gone or
/// restarted, and the hook went with it.
pub async fn unhook_app(hook: &AppHook, port: u16) -> Unhooked {
    let mut out = Unhooked::default();
    match VmServiceClient::connect(&hook.vm_service_uri).await {
        Ok(client) => match inject::uninstall(&client).await {
            Ok((restored, n)) => {
                out.override_restored = restored;
                out.clients_restored = n;
            }
            Err(e) => out
                .warnings
                .push(format!("could not remove the hook: {e:#}")),
        },
        Err(e) => out.warnings.push(format!(
            "app not reachable ({e:#}); a stopped or restarted app has no hook left"
        )),
    }
    if let Some(serial) = &hook.adb_reverse {
        if let Err(e) = inject::adb_reverse(serial.as_deref(), port, true) {
            out.warnings.push(format!("{e:#}"));
        }
    }
    out
}

/// Whether the app at `uri` still has the hook (a hot restart removes it).
pub async fn is_hooked(uri: &str) -> Result<bool> {
    let client = VmServiceClient::connect(uri).await?;
    Ok(inject::probe(&client).await?.hooked)
}
