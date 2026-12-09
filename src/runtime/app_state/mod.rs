//! What the app shows and keeps across a deep link or a process death: the
//! device the app runs on ([`AppTarget`]), the route and screen before and
//! after ([`snapshot`]) and what was lost ([`diff`]).
//!
//! The MCP tools `deep_link` and `simulate_process_death` (and the
//! `deeplink` flow step) are built from these pieces; restarting the app and
//! re-attaching to it is the MCP session layer's job.

pub mod diff;
pub mod snapshot;

use serde::Serialize;
use std::path::Path;

use super::native::lifecycle::{self, LinkSent};
use super::native::{app_id, NativeTarget, Runner, Tools};

pub use diff::{lost_state, Lost};
pub use snapshot::{Snapshot, WaitOutcome};

/// A device Falcon can open links in and restart the app on, with the app's
/// id there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "platform", rename_all = "snake_case")]
pub enum AppTarget {
    Android { serial: String, package: String },
    IosSimulator { udid: String, bundle: String },
}

impl AppTarget {
    /// The target for `native`, reading the app id from the project.
    /// `feature` names the tool in errors. Anything but an Android device or
    /// a booted iOS simulator is refused with the reason.
    pub fn resolve(native: &NativeTarget, project: &Path, feature: &str) -> Result<Self, String> {
        match native {
            NativeTarget::AndroidEmulator { serial } | NativeTarget::AndroidDevice { serial } => {
                Ok(AppTarget::Android {
                    serial: serial.clone(),
                    package: app_id::android_package(project)?,
                })
            }
            NativeTarget::IosSimulator { udid, name, booted } => {
                if !booted {
                    return Err(format!(
                        "The iOS simulator {name} ({udid}) is not booted; boot it or pick another device"
                    ));
                }
                Ok(AppTarget::IosSimulator {
                    udid: udid.clone(),
                    bundle: app_id::ios_bundle_id(project)?,
                })
            }
            other => Err(unsupported(feature, other)),
        }
    }

    pub fn device(&self) -> &str {
        match self {
            AppTarget::Android { serial, .. } => serial,
            AppTarget::IosSimulator { udid, .. } => udid,
        }
    }

    /// The Android package or iOS bundle id.
    pub fn app_id(&self) -> &str {
        match self {
            AppTarget::Android { package, .. } => package,
            AppTarget::IosSimulator { bundle, .. } => bundle,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            AppTarget::Android { .. } => "android",
            AppTarget::IosSimulator { .. } => "ios-simulator",
        }
    }

    /// Open `uri` in the app (launching it if it is not running).
    pub fn open_link(
        &self,
        uri: &str,
        runner: &dyn Runner,
        tools: &Tools,
    ) -> Result<LinkSent, String> {
        match self {
            AppTarget::Android { serial, package } => {
                lifecycle::open_link_android(serial, uri, package, runner, tools)
            }
            AppTarget::IosSimulator { udid, .. } => {
                lifecycle::open_link_ios(udid, uri, runner, tools)
            }
        }
    }

    /// The app's process id, if it runs.
    pub fn pid(&self, runner: &dyn Runner, tools: &Tools) -> Option<u32> {
        match self {
            AppTarget::Android { serial, package } => {
                lifecycle::android_pid(serial, package, runner, tools)
            }
            AppTarget::IosSimulator { udid, bundle } => {
                lifecycle::ios_pid(udid, bundle, runner, tools)
            }
        }
    }

    /// Make sure the app is not running (force-stop / terminate).
    pub fn stop(&self, runner: &dyn Runner, tools: &Tools) {
        match self {
            AppTarget::Android { serial, package } => {
                lifecycle::stop_android(serial, package, runner, tools)
            }
            AppTarget::IosSimulator { udid, bundle } => {
                lifecycle::stop_ios(udid, bundle, runner, tools)
            }
        }
    }

    /// The VM Service URL the running app (process `pid`) logged, read from
    /// logcat or the simulator's log.
    pub fn logged_vm_service_url(
        &self,
        pid: u32,
        runner: &dyn Runner,
        tools: &Tools,
    ) -> Option<String> {
        let log = match self {
            AppTarget::Android { serial, .. } => {
                lifecycle::android_flutter_log(serial, pid, runner, tools)
            }
            AppTarget::IosSimulator { udid, .. } => {
                lifecycle::ios_vm_service_log(udid, pid, runner, tools)
            }
        };
        log.ok().and_then(|l| lifecycle::parse_vm_service_url(&l))
    }
}

/// `<feature> is not supported for <kind>: <reason>`.
pub fn unsupported(feature: &str, target: &NativeTarget) -> String {
    let reason = match target {
        NativeTarget::MacOs => {
            "desktop apps have no command Falcon can use to deliver a link".to_string()
        }
        NativeTarget::Unsupported { kind, .. } if kind == "ios-device" => {
            "physical iPhones and iPads have no command-line way to open a link in an app; use an iOS simulator".to_string()
        }
        NativeTarget::Unsupported { reason, .. } => reason.clone(),
        _ => "this device kind is not handled".to_string(),
    };
    format!(
        "{feature} is not supported for {}: {reason}. It works on Android devices and emulators and booted iOS simulators",
        target.kind()
    )
}

/// Whether the route the app shows is the one expected. Trailing slashes
/// are ignored, and when `expected` has no query or fragment, neither does
/// the comparison (`/item/7?ref=x` matches `/item/7`).
pub fn route_matches(expected: &str, actual: &str) -> bool {
    fn norm(s: &str) -> &str {
        let s = s.trim();
        let t = s.trim_end_matches('/');
        if t.is_empty() {
            if s.is_empty() {
                ""
            } else {
                "/"
            }
        } else {
            t
        }
    }
    let (expected, actual) = (norm(expected), norm(actual));
    if expected == actual {
        return true;
    }
    if expected.contains(['?', '#']) {
        return false;
    }
    let path = actual.split(['?', '#']).next().unwrap_or(actual);
    norm(path) == expected
}

#[cfg(test)]
mod tests;
