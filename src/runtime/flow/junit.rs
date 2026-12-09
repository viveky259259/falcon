//! JUnit XML for a flow run, so CI shows each step as a test case.
//!
//! One `<testsuite>` per flow, one `<testcase>` per step. A failed step
//! carries a `<failure>` with the error, near matches and the failure
//! screenshot (also as a `[[ATTACHMENT|path]]` line, which Jenkins and
//! GitLab pick up); a step that never ran is `<skipped>`.

use std::fmt::Write as _;

use super::runner::{FlowResult, StepResult, StepStatus};

/// Render `results` (one per target or flow) as a JUnit XML document.
pub fn render(results: &[FlowResult]) -> String {
    let total = |f: fn(&FlowResult) -> usize| results.iter().map(f).sum::<usize>();
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        xml,
        "<testsuites name=\"falcon flow\" tests=\"{}\" failures=\"{}\" skipped=\"{}\" errors=\"0\" time=\"{}\">",
        total(|r| r.summary.total),
        total(|r| r.summary.failed),
        total(|r| r.summary.skipped),
        secs(results.iter().map(|r| r.duration_ms).sum()),
    );
    for result in results {
        suite(&mut xml, result);
    }
    xml.push_str("</testsuites>\n");
    xml
}

fn suite(xml: &mut String, result: &FlowResult) {
    let _ = writeln!(
        xml,
        "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" skipped=\"{}\" errors=\"0\" time=\"{}\">",
        escape(&result.flow),
        result.summary.total,
        result.summary.failed,
        result.summary.skipped,
        secs(result.duration_ms),
    );
    let _ = writeln!(
        xml,
        "    <properties><property name=\"target\" value=\"{}\"/></properties>",
        escape(&result.target)
    );
    let classname = format!("falcon.flow.{}", result.flow);
    for step in &result.steps {
        case(xml, &classname, step);
    }
    xml.push_str("  </testsuite>\n");
}

fn case(xml: &mut String, classname: &str, step: &StepResult) {
    let _ = write!(
        xml,
        "    <testcase classname=\"{}\" name=\"{}\" time=\"{}\"",
        escape(classname),
        escape(&format!("{:02} {}", step.index, step.name)),
        secs(step.duration_ms),
    );
    match step.status {
        StepStatus::Passed => xml.push_str("/>\n"),
        StepStatus::Skipped => {
            xml.push_str(">\n      <skipped message=\"not run: an earlier step failed\"/>\n    </testcase>\n");
        }
        StepStatus::Failed => {
            let error = step.error.as_deref().unwrap_or("step failed");
            let first_line = error.lines().next().unwrap_or(error);
            let mut body = error.to_string();
            if !step.near_matches.is_empty() {
                body.push_str("\n\nNear matches on screen:");
                for m in &step.near_matches {
                    let _ = write!(body, "\n  {m}");
                }
            }
            if let Some(shot) = &step.screenshot {
                let _ = write!(body, "\n\nScreenshot: {shot}");
            }
            let _ = write!(
                xml,
                ">\n      <failure message=\"{}\" type=\"{}\">{}</failure>\n",
                escape(first_line),
                escape(&step.action),
                escape(&body)
            );
            if let Some(shot) = &step.screenshot {
                let _ = writeln!(
                    xml,
                    "      <system-out>[[ATTACHMENT|{}]]</system-out>",
                    escape(shot)
                );
            }
            xml.push_str("    </testcase>\n");
        }
    }
}

fn secs(ms: u64) -> String {
    format!("{:.3}", ms as f64 / 1000.0)
}

/// Escape text for an XML attribute or element, dropping characters XML 1.0
/// does not allow.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::flow::runner::Summary;
    use serde_json::json;

    fn row(index: usize, status: StepStatus) -> StepResult {
        StepResult {
            index,
            action: "tap".into(),
            name: r#"tap {"find":{"text":"<Go & see>"}}"#.to_string(),
            status,
            duration_ms: 1500,
            error: None,
            near_matches: Vec::new(),
            screenshot: None,
        }
    }

    fn result() -> FlowResult {
        let mut failed = row(2, StepStatus::Failed);
        failed.error = Some("No widget on screen matches {\"text\":\"Go\"}\nmore".into());
        failed.near_matches = vec![json!({"type": "Text", "label": "Go!"})];
        failed.screenshot = Some("out/02-failure.png".into());
        FlowResult {
            flow: "login".into(),
            passed: false,
            target: "ws://127.0.0.1:1/x=/ws".into(),
            duration_ms: 3200,
            summary: Summary {
                total: 3,
                passed: 1,
                failed: 1,
                skipped: 1,
            },
            steps: vec![
                row(1, StepStatus::Passed),
                failed,
                row(3, StepStatus::Skipped),
            ],
        }
    }

    #[test]
    fn renders_one_case_per_step() {
        let xml = render(&[result()]);
        assert!(xml.starts_with("<?xml"));
        assert!(xml.contains(
            "<testsuites name=\"falcon flow\" tests=\"3\" failures=\"1\" skipped=\"1\" errors=\"0\" time=\"3.200\">"
        ));
        assert!(xml.contains("<testsuite name=\"login\" tests=\"3\" failures=\"1\""));
        assert_eq!(xml.matches("<testcase ").count(), 3);
        assert!(xml.contains("classname=\"falcon.flow.login\" name=\"01 tap"));
        assert!(xml.contains("time=\"1.500\"/>"));
        assert!(xml.contains("<skipped message=\"not run: an earlier step failed\"/>"));
        assert!(xml.contains(
            "<failure message=\"No widget on screen matches {&quot;text&quot;:&quot;Go&quot;}\" type=\"tap\">"
        ));
        assert!(xml.contains("Near matches on screen:"));
        assert!(xml.contains("<system-out>[[ATTACHMENT|out/02-failure.png]]</system-out>"));
        assert!(xml.trim_end().ends_with("</testsuites>"));
    }

    #[test]
    fn escapes_markup_and_drops_control_characters() {
        assert_eq!(
            escape("<a href='x'>&\"\u{1}\n"),
            "&lt;a href=&apos;x&apos;&gt;&amp;&quot;\n"
        );
        let xml = render(&[result()]);
        assert!(xml.contains("&lt;Go &amp;"), "{xml}");
        assert!(!xml.contains("<Go"));
    }

    #[test]
    fn passing_run_has_no_failures() {
        let mut r = result();
        r.steps.truncate(1);
        r.summary = Summary {
            total: 1,
            passed: 1,
            failed: 0,
            skipped: 0,
        };
        r.passed = true;
        let xml = render(&[r]);
        assert!(!xml.contains("<failure"));
        assert!(xml.contains("failures=\"0\""));
    }
}
