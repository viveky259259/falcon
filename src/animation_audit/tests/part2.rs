use super::*;

#[test]
fn test_anim_severity_score_penalty() {
    assert_eq!(AnimSeverity::Error.score_penalty(), -15);
    assert_eq!(AnimSeverity::Warning.score_penalty(), -8);
    assert_eq!(AnimSeverity::Info.score_penalty(), -3);
}

#[test]
fn test_anim_severity_as_str() {
    assert_eq!(AnimSeverity::Error.as_str(), "ERROR");
    assert_eq!(AnimSeverity::Warning.as_str(), "WARNING");
    assert_eq!(AnimSeverity::Info.as_str(), "INFO");
}

#[test]
fn test_anim_severity_colored_str_contains_label() {
    // colored_str may contain ANSI escape codes; just check label text is present
    assert!(AnimSeverity::Error.colored_str().contains("ERROR"));
    assert!(AnimSeverity::Warning.colored_str().contains("WARNING"));
    assert!(AnimSeverity::Info.colored_str().contains("INFO"));
}

#[test]
fn test_count_animation_controllers_zero() {
    let content = "Widget build(BuildContext ctx) { return Container(); }";
    assert_eq!(count_animation_controllers(content), 0);
}

#[test]
fn test_count_animation_controllers_one() {
    let content = "final ctrl = AnimationController(vsync: this);";
    assert_eq!(count_animation_controllers(content), 1);
}

#[test]
fn test_count_animation_controllers_multiple() {
    let content = "AnimationController(\n) AnimationController( AnimationController(";
    assert_eq!(count_animation_controllers(content), 3);
}

#[test]
fn test_extract_duration_ms_basic() {
    let block = "duration: Duration(milliseconds: 300),";
    assert_eq!(extract_duration_ms(block), Some(300));
}

#[test]
fn test_extract_duration_ms_no_duration_key() {
    let block = "curve: Curves.easeIn,";
    assert_eq!(extract_duration_ms(block), None);
}

#[test]
fn test_extract_duration_ms_duration_key_no_milliseconds() {
    // Seconds count too: a 2 s animation is 2000 ms.
    let block = "duration: Duration(seconds: 2),";
    assert_eq!(extract_duration_ms(block), Some(2000));
}

#[test]
fn extract_duration_ms_combines_units() {
    let block = "duration: const Duration(seconds: 1, milliseconds: 500),";
    assert_eq!(extract_duration_ms(block), Some(1500));
}

#[test]
fn implicit_animation_duration_not_borrowed_from_next_widget() {
    let src = "Column(children: [
  AnimatedContainer(
    duration: const Duration(seconds: 5),
    color: Colors.red,
  ),
  AnimatedOpacity(
    opacity: 0.5,
    duration: const Duration(milliseconds: 50),
    child: const SizedBox(),
  ),
]);";
    let lines: Vec<&str> = src.lines().collect();
    let issues = check_implicit_animation_duration(Path::new("a.dart"), &lines);
    let found: Vec<(usize, &str)> = issues.iter().map(|i| (i.line, i.detail.as_str())).collect();
    assert_eq!(issues.len(), 2, "{found:?}");
    assert!(issues[0].detail.contains("5000ms"), "{found:?}");
    assert_eq!(issues[0].line, 2);
    assert!(issues[1].detail.contains("50ms"), "{found:?}");
    assert_eq!(issues[1].line, 6);
}

#[test]
fn audit_skips_dart_tool_and_rejects_missing_path() {
    let dir = tempfile::TempDir::new().unwrap();
    let tool = dir.path().join(".dart_tool/x");
    std::fs::create_dir_all(&tool).unwrap();
    std::fs::write(
        tool.join("gen.dart"),
        "class G { final c = AnimationController(); }",
    )
    .unwrap();
    let report = audit_animations(dir.path()).unwrap();
    assert_eq!(report.files_scanned, 0);
    assert!(audit_animations(&dir.path().join("missing")).is_err());
}

#[test]
fn test_extract_duration_ms_short_milliseconds_key() {
    // Matches the `milliseconds:` branch (without leading `Duration(`)
    let block = "  duration: const Duration(milliseconds: 150)";
    assert_eq!(extract_duration_ms(block), Some(150));
}

#[test]
fn test_extract_duration_ms_zero() {
    let block = "duration: Duration(milliseconds: 0),";
    assert_eq!(extract_duration_ms(block), Some(0));
}

#[test]
fn test_extract_duration_ms_large_value() {
    let block = "duration: Duration(milliseconds: 5000),";
    assert_eq!(extract_duration_ms(block), Some(5000));
}

#[test]
fn test_find_class_start_found() {
    let lines = vec!["class Foo {", "  void bar() {}", "}"];
    assert_eq!(find_class_start(&lines, 2), 0);
}

#[test]
fn test_find_class_start_no_class_returns_zero() {
    let lines = vec!["void foo() {}", "  int x = 1;", "}"];
    assert_eq!(find_class_start(&lines, 2), 0);
}

#[test]
fn test_find_class_start_nested() {
    let lines = vec!["class Outer {", "  class Inner {", "    int x;", "  }", "}"];
    // From line 3 ("}"), searching back should find "class Inner" at 1
    assert_eq!(find_class_start(&lines, 3), 1);
}

#[test]
fn test_find_class_end_simple() {
    let lines = vec!["class Foo {", "  int x;", "}"];
    assert_eq!(find_class_end(&lines, 0), Some(2));
}

#[test]
fn test_find_class_end_no_closing_brace() {
    let lines = vec!["class Foo {", "  int x;"];
    assert_eq!(find_class_end(&lines, 0), None);
}

#[test]
fn test_find_class_end_nested_braces() {
    let lines = vec![
        "class Foo {",
        "  void bar() {",
        "    if (x) {",
        "    }",
        "  }",
        "}",
    ];
    assert_eq!(find_class_end(&lines, 0), Some(5));
}

#[test]
fn test_find_builder_start_found() {
    let lines = vec![
        "AnimatedBuilder(",
        "  animation: ctrl,",
        "  builder: (ctx, child) {",
        "  },",
        ")",
    ];
    assert_eq!(find_builder_start(&lines, 0), Some(2));
}

#[test]
fn test_find_builder_start_not_found() {
    let lines = vec!["AnimatedBuilder(", "  animation: ctrl,", ")"];
    assert_eq!(find_builder_start(&lines, 0), None);
}

#[test]
fn test_find_builder_end_simple() {
    let lines = vec![
        "  builder: (ctx, child) {",
        "    return Container();",
        "  },",
        ")",
    ];
    assert_eq!(find_builder_end(&lines, 0), Some(0));
}

#[test]
fn test_find_builder_end_multiline() {
    // find_builder_end counts ( and ) chars per line.
    // Line 0 "  builder: (ctx, child) =>" has one ( and one ) → balanced at line 0.
    let lines = vec![
        "  builder: (ctx, child) =>",
        "    Transform.rotate(",
        "      angle: ctrl.value,",
        "      child: child,",
        "    ),",
    ];
    assert_eq!(find_builder_end(&lines, 0), Some(0));
}

#[test]
fn test_find_builder_end_unmatched_multiline() {
    // builder: ( spans multiple lines before closing )
    let lines = vec!["  builder: (ctx,", "    child) =>", "    Container(),"];
    // Line 0: one ( → count=1; line 1: one ) → count=0, found → Some(1)
    assert_eq!(find_builder_end(&lines, 0), Some(1));
}

#[test]
fn test_find_builder_end_no_parens() {
    let lines = vec!["  builder: no_parens_here"];
    assert_eq!(find_builder_end(&lines, 0), None);
}

#[test]
fn test_missing_disposal_detection() {
    let content = r#"
class MyAnimation extends State {
  late AnimationController controller;

  @override
  void initState() {
    controller = AnimationController(duration: Duration(seconds: 1));
    super.initState();
  }

  // No dispose method!
}
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_missing_disposal(Path::new("test.dart"), &lines);
    assert!(!issues.is_empty());
    assert_eq!(issues[0].severity, AnimSeverity::Error);
    assert!(issues[0]
        .category
        .contains("Missing AnimationController disposal"));
}

#[test]
fn test_missing_disposal_clean_with_dispose() {
    let content = r#"
class MyAnimation extends State {
  late AnimationController controller;

  @override
  void initState() {
    controller = AnimationController(vsync: this, duration: Duration(seconds: 1));
  }

  @override
  void dispose() {
    controller.dispose();
    super.dispose();
  }
}
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_missing_disposal(Path::new("test.dart"), &lines);
    assert!(
        issues.is_empty(),
        "Should not flag when dispose() is present"
    );
}

#[test]
fn test_missing_disposal_comment_does_not_suppress() {
    // dispose() only appears in a comment — should still flag
    let content = r#"
class BadAnim extends State {
  void init() {
    controller = AnimationController(vsync: this);
    // remember to call dispose()
  }
}
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_missing_disposal(Path::new("test.dart"), &lines);
    assert!(
        !issues.is_empty(),
        "Comment-only dispose reference should still flag"
    );
}

#[test]
fn test_setstate_in_listener_detection() {
    let content = r#"
controller.addListener(() {
  setState(() {
    value = controller.value;
  });
});
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_setstate_in_listener(Path::new("test.dart"), &lines);
    assert!(!issues.is_empty());
    assert_eq!(issues[0].severity, AnimSeverity::Error);
    assert!(issues[0]
        .category
        .contains("setState inside animation listener"));
}

#[test]
fn test_setstate_in_listener_clean() {
    let content = r#"
controller.addListener(() {
  // just read the value
  print(controller.value);
});
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_setstate_in_listener(Path::new("test.dart"), &lines);
    assert!(
        issues.is_empty(),
        "Should not flag listener without setState"
    );
}

#[test]
fn test_setstate_in_listener_set_state_far_away() {
    // setState appears more than 5 lines after addListener — should NOT flag
    let content = "controller.addListener(() {\n  doA();\n  doB();\n  doC();\n  doD();\n  doE();\n  setState(() {});\n});\n";
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_setstate_in_listener(Path::new("test.dart"), &lines);
    assert!(
        issues.is_empty(),
        "setState beyond 5-line window should not flag"
    );
}

#[test]
fn test_network_call_in_listener() {
    let content = r#"
controller.addListener(() {
  http.get(Uri.parse('https://example.com'));
});
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_heavy_computation_in_callbacks(Path::new("test.dart"), &lines);
    assert!(!issues.is_empty());
    assert_eq!(issues[0].severity, AnimSeverity::Error);
    assert!(issues[0]
        .category
        .contains("Heavy computation in animation callbacks"));
}

#[test]
fn test_future_delayed_in_listener() {
    let content =
        "controller.addListener(() {\n  Future.delayed(Duration(ms: 100), doSomething);\n});\n";
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_heavy_computation_in_callbacks(Path::new("test.dart"), &lines);
    assert!(!issues.is_empty());
    assert_eq!(issues[0].severity, AnimSeverity::Warning);
    assert!(issues[0]
        .category
        .contains("Heavy computation in animation callbacks"));
}

#[test]
fn test_heavy_computation_clean() {
    let content = "controller.addListener(() {\n  print(ctrl.value);\n});\n";
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_heavy_computation_in_callbacks(Path::new("test.dart"), &lines);
    assert!(issues.is_empty(), "Clean listener should not flag");
}

#[test]
fn test_animation_duration_too_fast() {
    let content = r#"
AnimatedContainer(
  duration: Duration(milliseconds: 50),
  curve: Curves.easeIn,
)
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_implicit_animation_duration(Path::new("test.dart"), &lines);
    assert!(!issues.is_empty());
    assert_eq!(issues[0].severity, AnimSeverity::Info);
}

#[test]
fn test_animation_duration_too_slow() {
    let content = r#"
AnimatedOpacity(
  duration: Duration(milliseconds: 3000),
  opacity: 1.0,
)
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_implicit_animation_duration(Path::new("test.dart"), &lines);
    assert!(!issues.is_empty());
    assert_eq!(issues[0].severity, AnimSeverity::Warning);
}

#[test]
fn test_animation_duration_in_range_no_issue() {
    let content = "AnimatedContainer(\n  duration: Duration(milliseconds: 300),\n)\n";
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_implicit_animation_duration(Path::new("test.dart"), &lines);
    assert!(issues.is_empty(), "Duration 300ms is in acceptable range");
}

#[test]
fn test_animation_duration_no_animated_widget() {
    let content = "Container(\n  duration: Duration(milliseconds: 50),\n)\n";
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_implicit_animation_duration(Path::new("test.dart"), &lines);
    assert!(issues.is_empty(), "Non-animated widget should not flag");
}

#[test]
fn test_animation_duration_no_duration_present() {
    // AnimatedContainer but no duration: line — no issue
    let content = "AnimatedContainer(\n  color: Colors.red,\n)\n";
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_implicit_animation_duration(Path::new("test.dart"), &lines);
    assert!(issues.is_empty());
}

#[test]
fn test_chained_animation_then() {
    let content = r#"
controller.forward().then((_) {
  controller.reverse();
});
"#;
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_chained_animation_then(Path::new("test.dart"), &lines);
    assert!(!issues.is_empty());
    assert_eq!(issues[0].severity, AnimSeverity::Warning);
}

#[test]
fn test_chained_animation_then_clean() {
    let content = "controller.forward();\ncontroller.repeat(reverse: true);\n";
    let lines: Vec<&str> = content.lines().collect();
    let issues = check_chained_animation_then(Path::new("test.dart"), &lines);
    assert!(issues.is_empty(), "No .forward().then( means no issue");
}
