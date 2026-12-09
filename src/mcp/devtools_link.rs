//! Where to open Flutter DevTools for the app `run_app` started, and whether
//! its Falcon tab (the DevTools extension shipped in `falcon_cli`) is there.
//!
//! DevTools only shows an extension when the app depends on the package that
//! ships it; the first time, DevTools asks to enable it and saves the answer in
//! the project's `devtools_options.yaml`. Falcon never edits either file: it
//! reports the state and how to change it, so the agent can ask the user.

use serde_json::{json, Value};
use serde_yaml::Value as Yaml;
use std::path::Path;

/// The package whose DevTools extension is the Falcon tab.
pub const EXTENSION_PACKAGE: &str = "falcon_cli";

/// DevTools names an extension's screen `<package>_ext`.
const EXTENSION_SCREEN: &str = "falcon_cli_ext";

/// Whether the connected app can show the Falcon tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalconTab {
    /// `falcon_cli` is a dependency and `devtools_options.yaml` enables it.
    Enabled,
    /// `devtools_options.yaml` turns it off.
    Disabled,
    /// A dependency, not yet enabled: DevTools asks when it opens.
    NotEnabledYet,
    /// The app does not depend on `falcon_cli`.
    NotInstalled,
}

impl FalconTab {
    pub fn as_str(self) -> &'static str {
        match self {
            FalconTab::Enabled => "enabled",
            FalconTab::Disabled => "disabled",
            FalconTab::NotEnabledYet => "not_enabled_yet",
            FalconTab::NotInstalled => "not_installed",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            FalconTab::Enabled => {
                "Open falcon_tab_url to watch this session live in the Falcon tab of DevTools."
            }
            FalconTab::NotEnabledYet => {
                "Open falcon_tab_url. DevTools asks once to enable package:falcon_cli and saves the answer in devtools_options.yaml."
            }
            FalconTab::Disabled => {
                "devtools_options.yaml turns falcon_cli off. To show the Falcon tab, set `- falcon_cli: true` under `extensions:` and reopen DevTools."
            }
            FalconTab::NotInstalled => {
                "This app has no Falcon tab in DevTools. To add it, ask the user, then run `dart pub add dev:falcon_cli` (0.8.0 or later) in the project and start the app again with run_app."
            }
        }
    }
}

/// The Falcon tab's state for the Flutter project in `project`.
pub fn falcon_tab_state(project: &Path) -> FalconTab {
    if !depends_on(project, EXTENSION_PACKAGE) {
        return FalconTab::NotInstalled;
    }
    match extension_setting(project, EXTENSION_PACKAGE) {
        Some(true) => FalconTab::Enabled,
        Some(false) => FalconTab::Disabled,
        None => FalconTab::NotEnabledYet,
    }
}

fn read_yaml(path: &Path) -> Option<Yaml> {
    serde_yaml::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Whether `pubspec.yaml` lists `package` under dependencies or dev_dependencies.
fn depends_on(project: &Path, package: &str) -> bool {
    let Some(pubspec) = read_yaml(&project.join("pubspec.yaml")) else {
        return false;
    };
    ["dependencies", "dev_dependencies"]
        .iter()
        .any(|section| pubspec.get(*section).and_then(|s| s.get(package)).is_some())
}

/// `extensions: [- falcon_cli: true]` in `devtools_options.yaml`.
fn extension_setting(project: &Path, package: &str) -> Option<bool> {
    let options = read_yaml(&project.join("devtools_options.yaml"))?;
    options
        .get("extensions")?
        .as_sequence()?
        .iter()
        .find_map(|entry| entry.get(package)?.as_bool())
}

/// The DevTools page for the app: the address `flutter run` reported
/// (`app.devTools`), else the one the Dart Development Service serves next to
/// the VM Service (`ws://h:p/<token>/ws` → `http://h:p/<token>/devtools/`).
/// Returns the base (ending in `/`) without the `uri` query.
pub fn devtools_base(reported: Option<&str>, ws_uri: &str) -> Option<String> {
    let base = match reported {
        Some(uri) if uri.starts_with("http") => uri.split(['?', '#']).next()?.to_string(),
        _ => {
            let rest = ws_uri
                .strip_prefix("ws://")
                .map(|r| format!("http://{r}"))
                .or_else(|| {
                    ws_uri
                        .strip_prefix("wss://")
                        .map(|r| format!("https://{r}"))
                })?;
            let root = rest
                .strip_suffix("/ws")
                .or_else(|| rest.strip_suffix("/ws/"))?;
            format!("{root}/devtools/")
        }
    };
    Some(if base.ends_with('/') {
        base
    } else {
        format!("{base}/")
    })
}

/// The `devtools` block of `run_app`'s answer: where DevTools is, whether the
/// Falcon tab is available, and a link that opens it.
pub fn devtools_json(project: &Path, reported: Option<&str>, ws_uri: &str) -> Value {
    let state = falcon_tab_state(project);
    let Some(base) = devtools_base(reported, ws_uri) else {
        return json!({ "falcon_tab": state.as_str(), "hint": state.hint() });
    };
    let mut out = json!({
        "url": format!("{base}?uri={ws_uri}"),
        "falcon_tab": state.as_str(),
        "hint": state.hint(),
    });
    if matches!(state, FalconTab::Enabled | FalconTab::NotEnabledYet) {
        out["falcon_tab_url"] = json!(format!("{base}{EXTENSION_SCREEN}?uri={ws_uri}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const WS: &str = "ws://127.0.0.1:58662/AXkuC0Btx6s=/ws";

    fn project(pubspec: &str, options: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("pubspec.yaml"), pubspec).unwrap();
        if let Some(o) = options {
            fs::write(dir.path().join("devtools_options.yaml"), o).unwrap();
        }
        dir
    }

    const WITH_CLI: &str =
        "name: app\ndev_dependencies:\n  falcon_cli: ^0.8.0\n  flutter_test:\n    sdk: flutter\n";

    #[test]
    fn reads_dependency_and_devtools_options() {
        let none = project(
            "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n",
            None,
        );
        assert_eq!(falcon_tab_state(none.path()), FalconTab::NotInstalled);

        let pending = project(WITH_CLI, None);
        assert_eq!(falcon_tab_state(pending.path()), FalconTab::NotEnabledYet);

        let on = project(
            WITH_CLI,
            Some("description: x\nextensions:\n  - provider: false\n  - falcon_cli: true\n"),
        );
        assert_eq!(falcon_tab_state(on.path()), FalconTab::Enabled);

        let off = project(WITH_CLI, Some("extensions:\n  - falcon_cli: false\n"));
        assert_eq!(falcon_tab_state(off.path()), FalconTab::Disabled);

        // A path dependency (as in the repo's examples) counts too.
        let path_dep = project(
            "name: app\ndependencies:\n  falcon_cli:\n    path: ../falcon-dart\n",
            Some("extensions:\n"),
        );
        assert_eq!(falcon_tab_state(path_dep.path()), FalconTab::NotEnabledYet);
    }

    #[test]
    fn devtools_address_from_event_or_vm_service() {
        let derived = "http://127.0.0.1:58662/AXkuC0Btx6s=/devtools/";
        assert_eq!(devtools_base(None, WS).as_deref(), Some(derived));
        assert_eq!(
            devtools_base(Some("http://127.0.0.1:9100/devtools?uri=x"), WS).as_deref(),
            Some("http://127.0.0.1:9100/devtools/")
        );
        assert_eq!(
            devtools_base(None, "wss://host:1/t=/ws").as_deref(),
            Some("https://host:1/t=/devtools/")
        );
        assert_eq!(devtools_base(None, "http://not-a-ws-uri"), None);
    }

    #[test]
    fn links_open_the_falcon_tab_only_when_it_can_show() {
        let on = project(WITH_CLI, Some("extensions:\n  - falcon_cli: true\n"));
        let v = devtools_json(on.path(), None, WS);
        assert_eq!(v["falcon_tab"], "enabled");
        assert_eq!(
            v["url"],
            format!("http://127.0.0.1:58662/AXkuC0Btx6s=/devtools/?uri={WS}")
        );
        assert_eq!(
            v["falcon_tab_url"],
            format!("http://127.0.0.1:58662/AXkuC0Btx6s=/devtools/falcon_cli_ext?uri={WS}")
        );

        let none = project("name: app\n", None);
        let v = devtools_json(none.path(), None, WS);
        assert_eq!(v["falcon_tab"], "not_installed");
        assert!(v.get("falcon_tab_url").is_none());
        assert!(v["hint"]
            .as_str()
            .unwrap()
            .contains("dart pub add dev:falcon_cli"));
    }
}
