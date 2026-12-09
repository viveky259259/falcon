//! Hooking a running app to a mock server and unhooking it again, including
//! the Android `adb reverse` port mapping.

use anyhow::{bail, Result};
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
        "android" => {
            let reverse = inject::adb_reverse(device, port, false).await;
            if reverse.is_ok() {
                adb = Some(device.map(str::to_string));
            }
            let (address, note) = android_address(reverse, device, port)?;
            notes.extend(note);
            address
        }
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
                let _ = inject::adb_reverse(serial.as_deref(), port, true).await;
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

/// The mock address an Android app should dial, given how `adb reverse`
/// went. With the mapping in place it is the device's own loopback. Without
/// it the only way back to this machine is `10.0.2.2`, the emulator's alias
/// for its host; on a physical device that address may be some other machine
/// on the network, and the hook sends requests to the mock unencrypted, even
/// `https://` ones with their auth headers. So it is used only when the
/// device id names an emulator.
fn android_address(
    reverse: Result<()>,
    device: Option<&str>,
    port: u16,
) -> Result<(String, Option<String>)> {
    match reverse {
        Ok(()) => Ok((format!("127.0.0.1:{port}"), None)),
        Err(e) if device.is_some_and(|d| d.starts_with("emulator-")) => Ok((
            format!("10.0.2.2:{port}"),
            Some(format!(
                "{e:#}; using 10.0.2.2, the Android emulator's alias for this machine"
            )),
        )),
        Err(e) => bail!(
            "{e:#}. Without adb reverse the app could only dial 10.0.2.2, which reaches this \
             machine from an emulator but may be another host on a physical device's network, \
             and the hook sends requests (https ones too) to the mock unencrypted. Fix adb \
             (`adb devices` should list the device), or run the app on an emulator"
        ),
    }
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
        if let Err(e) = inject::adb_reverse(serial.as_deref(), port, true).await {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_uses_loopback_when_adb_reverse_works() {
        let (addr, note) = android_address(Ok(()), Some("R58M123"), 8787).unwrap();
        assert_eq!(addr, "127.0.0.1:8787");
        assert!(note.is_none());
    }

    #[test]
    fn android_falls_back_to_10_0_2_2_only_on_an_emulator() {
        let failed = || Err(anyhow::anyhow!("adb reverse failed: no devices"));
        let (addr, note) = android_address(failed(), Some("emulator-5554"), 9).unwrap();
        assert_eq!(addr, "10.0.2.2:9");
        assert!(note.unwrap().contains("emulator"));

        for device in [Some("R58M123"), None] {
            let err = android_address(failed(), device, 9).unwrap_err();
            assert!(format!("{err:#}").contains("unencrypted"), "{err:#}");
        }
    }
}
