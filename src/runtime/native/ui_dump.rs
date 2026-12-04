//! Native Android UI as text, from `uiautomator dump`, so a system dialog
//! that Flutter cannot see can still be read.

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

use super::command::{Runner, Tools};
use super::detect_target;

const DUMP_TIMEOUT: Duration = Duration::from_secs(25);

/// One on-screen native element worth reporting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NativeElement {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub content_desc: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub resource_id: String,
    /// Short class name, e.g. `Button`.
    pub class: String,
    pub clickable: bool,
    /// `[left, top, right, bottom]` in device pixels.
    pub bounds: [i32; 4],
    #[serde(skip_serializing_if = "String::is_empty")]
    pub package: String,
}

/// `adb -s <serial> exec-out uiautomator dump /dev/tty`: the hierarchy XML.
pub fn dump(serial: &str, runner: &dyn Runner, tools: &Tools) -> Result<String, String> {
    let out = runner.run(
        &tools.adb,
        &["-s", serial, "exec-out", "uiautomator", "dump", "/dev/tty"],
        DUMP_TIMEOUT,
    )?;
    let text = out.stdout_text();
    if !text.contains("<hierarchy") {
        return Err(format!(
            "`uiautomator dump` returned no UI hierarchy: {}",
            out.message().chars().take(300).collect::<String>()
        ));
    }
    Ok(text)
}

fn unescape(s: &str) -> String {
    let mut out = s
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#10;", "\n");
    if let Ok(re) = Regex::new(r"&#(\d+);") {
        out = re
            .replace_all(&out, |c: &regex::Captures| {
                c[1].parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(String::from)
                    .unwrap_or_default()
            })
            .into_owned();
    }
    out.replace("&amp;", "&")
}

fn bounds(value: &str) -> Option<[i32; 4]> {
    let nums: Vec<i32> = value
        .split(|c: char| !c.is_ascii_digit() && c != '-')
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    nums.try_into().ok()
}

/// Every `<node>` with text, a content description or a click action, in
/// document (top-to-bottom, back-to-front) order, at most `limit`.
pub fn parse(xml: &str, limit: usize) -> Vec<NativeElement> {
    let (Ok(node), Ok(attr)) = (
        Regex::new(r"<node\b([^>]*)>"),
        Regex::new(r#"([\w-]+)="([^"]*)""#),
    ) else {
        return Vec::new();
    };
    node.captures_iter(xml)
        .filter_map(|n| {
            let mut e = NativeElement {
                text: String::new(),
                content_desc: String::new(),
                resource_id: String::new(),
                class: String::new(),
                clickable: false,
                bounds: [0; 4],
                package: String::new(),
            };
            for a in attr.captures_iter(&n[1]) {
                let value = unescape(&a[2]);
                match &a[1] {
                    "text" => e.text = value,
                    "content-desc" => e.content_desc = value,
                    "resource-id" => e.resource_id = value,
                    "class" => e.class = value.rsplit('.').next().unwrap_or("").to_string(),
                    "clickable" => e.clickable = value == "true",
                    "bounds" => e.bounds = bounds(&value).unwrap_or([0; 4]),
                    "package" => e.package = value,
                    _ => {}
                }
            }
            let useful =
                !e.text.trim().is_empty() || !e.content_desc.trim().is_empty() || e.clickable;
            useful.then_some(e)
        })
        .take(limit)
        .collect()
}

/// The `native` section of `widget_tree`: native Android UI on screen
/// (system dialogs included) as a compact element list, or an `error`
/// saying why it is unavailable.
pub fn section(device: Option<&str>, limit: usize, runner: &dyn Runner, tools: &Tools) -> Value {
    let Some(device) = device else {
        return json!({ "error": "no device: pass `device` or start the app with run_app" });
    };
    let target = detect_target(device, runner, tools);
    let Some(serial) = target.android_serial() else {
        return json!({
            "error": format!(
                "native UI text is only available on Android (uiautomator); {device} is {}",
                target.kind()
            )
        });
    };
    match dump(serial, runner, tools) {
        Ok(xml) => json!({
            "source": "uiautomator",
            "device": serial,
            "coordinates": "device pixels",
            "elements": parse(&xml, limit),
        }),
        Err(e) => json!({ "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::super::command::fake::{tools, FakeRunner};
    use super::*;

    const DIALOG: &str = r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation="0"><node index="0" text="" resource-id="" class="android.widget.FrameLayout" package="com.google.android.permissioncontroller" content-desc="" clickable="false" bounds="[0,0][1080,2400]"><node index="0" text="Allow &lt;b&gt;Camera App&lt;/b&gt; to take pictures &amp; record video?" resource-id="com.android.permissioncontroller:id/permission_message" class="android.widget.TextView" package="com.google.android.permissioncontroller" content-desc="" clickable="false" bounds="[126,1001][954,1145]" /><node index="1" text="While using the app" resource-id="com.android.permissioncontroller:id/permission_allow_foreground_only_button" class="android.widget.Button" package="com.google.android.permissioncontroller" content-desc="" clickable="true" bounds="[84,1210][996,1336]" /><node index="2" text="" resource-id="" class="android.widget.ImageView" package="com.google.android.permissioncontroller" content-desc="Close" clickable="true" bounds="[960,40][1040,120]" /></node></hierarchy>UI hierchary dumped to: /dev/tty"#;

    #[test]
    fn parses_a_permission_dialog_into_elements() {
        let elements = parse(DIALOG, 50);
        assert_eq!(elements.len(), 3, "{elements:?}");
        assert_eq!(
            elements[0].text,
            "Allow <b>Camera App</b> to take pictures & record video?"
        );
        assert!(!elements[0].clickable);
        assert_eq!(elements[1].text, "While using the app");
        assert_eq!(elements[1].class, "Button");
        assert!(elements[1].clickable);
        assert_eq!(elements[1].bounds, [84, 1210, 996, 1336]);
        assert!(elements[1]
            .resource_id
            .ends_with("permission_allow_foreground_only_button"));
        assert_eq!(elements[2].content_desc, "Close");
        assert_eq!(parse(DIALOG, 1).len(), 1);
        assert!(parse("garbage", 10).is_empty());
    }

    #[test]
    fn unescapes_numeric_entities() {
        assert_eq!(unescape("a&#10;b &#233; &amp;lt;"), "a\nb é &lt;");
    }

    #[test]
    fn dump_runs_uiautomator_and_checks_the_output() {
        let runner = FakeRunner::new().on(
            "exec-out uiautomator dump /dev/tty",
            0,
            DIALOG.as_bytes(),
            "",
        );
        assert!(dump("emulator-5554", &runner, &tools())
            .unwrap()
            .contains("<hierarchy"));
        assert_eq!(
            runner.calls()[0],
            "adb -s emulator-5554 exec-out uiautomator dump /dev/tty"
        );
        let broken =
            FakeRunner::new().on("uiautomator", 0, b"ERROR: could not get idle state.", "");
        let err = dump("emulator-5554", &broken, &tools()).unwrap_err();
        assert!(err.contains("idle state"), "{err}");
    }

    #[test]
    fn section_lists_android_ui_and_explains_other_targets() {
        let runner = FakeRunner::new()
            .on(
                "adb devices",
                0,
                b"List of devices attached\nemulator-5554\tdevice\n",
                "",
            )
            .on("uiautomator dump", 0, DIALOG.as_bytes(), "");
        let v = section(Some("emulator-5554"), 10, &runner, &tools());
        assert_eq!(v["source"], "uiautomator");
        assert_eq!(v["elements"][1]["text"], "While using the app");
        let ios = section(Some("macos"), 10, &runner, &tools());
        assert!(ios["error"]
            .as_str()
            .unwrap()
            .contains("only available on Android"));
        assert!(section(None, 10, &runner, &tools())["error"].is_string());
    }
}
