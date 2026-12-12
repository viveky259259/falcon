
use super::*;
use std::fs;
use std::io::Write;
use tempfile::TempDir;

// ── helpers ──────────────────────────────────────────────────────────────

/// Write `content` to `<dir>/<name>` and return the path.
fn write_file(dir: &std::path::Path, name: &str, content: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut f = fs::File::create(&path).unwrap();
    write!(f, "{}", content).unwrap();
    path
}

/// Run `check_kotlin_channel_issues` on in-memory source and collect issues.
fn run_kotlin(source: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let fake_path = std::path::Path::new("test.kt");
    check_kotlin_channel_issues(fake_path, source, &mut issues);
    issues
}

/// Run `check_swift_channel_issues` on in-memory source and collect issues.
fn run_swift(source: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let fake_path = std::path::Path::new("test.swift");
    check_swift_channel_issues(fake_path, source, &mut issues);
    issues
}

// ── extract_string_literal ────────────────────────────────────────────────

#[test]
fn extract_string_literal_basic() {
    assert_eq!(
        extract_string_literal(r#"MethodChannel("mychannel")"#),
        Some("mychannel".to_string())
    );
}

#[test]
fn extract_string_literal_returns_first_quoted_segment() {
    assert_eq!(
        extract_string_literal(r#"val ch = MethodChannel("com.example/channel", codec)"#),
        Some("com.example/channel".to_string())
    );
}

#[test]
fn extract_string_literal_empty_string() {
    assert_eq!(extract_string_literal(r#"foo("")"#), Some("".to_string()));
}

#[test]
fn extract_string_literal_no_quotes_returns_none() {
    assert_eq!(extract_string_literal("no quotes here"), None);
}

#[test]
fn extract_string_literal_single_quote_returns_none() {
    // Only one `"` — start found but end not found
    assert_eq!(extract_string_literal(r#"prefix "only_open"#), None);
}

// ── check_kotlin_channel_issues — channel naming ──────────────────────────

#[test]
fn kotlin_channel_naming_no_slash_or_dot_triggers() {
    let src = r#"val channel = MethodChannel(flutterEngine.dartExecutor, "mychannel")"#;
    let issues = run_kotlin(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-channel-naming");
    assert!(issues[0].message.contains("mychannel"));
    assert_eq!(issues[0].line, 1);
}

#[test]
fn kotlin_channel_naming_with_slash_is_clean() {
    let src = r#"val channel = MethodChannel(executor, "com.example/channel")"#;
    let issues = run_kotlin(src);
    assert!(issues.iter().all(|i| i.rule != "platform-channel-naming"));
}

#[test]
fn kotlin_channel_naming_with_dot_is_clean() {
    let src = r#"val channel = MethodChannel(executor, "com.example.channel")"#;
    let issues = run_kotlin(src);
    assert!(issues.iter().all(|i| i.rule != "platform-channel-naming"));
}

#[test]
fn kotlin_channel_naming_no_quote_no_trigger() {
    // MethodChannel present but no string literal
    let src = "val channel = MethodChannel(executor, name)";
    let issues = run_kotlin(src);
    assert!(issues.iter().all(|i| i.rule != "platform-channel-naming"));
}

// ── check_kotlin_channel_issues — empty catch ─────────────────────────────

#[test]
fn kotlin_empty_catch_curly_triggers() {
    let src = "} catch (e: Exception) {}";
    let issues = run_kotlin(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-empty-catch");
}

#[test]
fn kotlin_empty_catch_spaced_curly_triggers() {
    let src = "} catch (e: Exception) { }";
    let issues = run_kotlin(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-empty-catch");
}

#[test]
fn kotlin_empty_catch_in_next_lines_triggers() {
    // The check looks at next 3 lines joined; put `{}` on the following line.
    let src = "} catch (e: Exception) {\n  {}\n}";
    let issues = run_kotlin(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-empty-catch");
}

#[test]
fn kotlin_catch_with_flutter_error_no_trigger() {
    let src = "} catch (e: FlutterError) {}";
    let issues = run_kotlin(src);
    assert!(issues.iter().all(|i| i.rule != "platform-empty-catch"));
}

#[test]
fn kotlin_catch_exception_with_body_no_trigger() {
    let src = "} catch (e: Exception) {\n    result.error(\"ERR\", e.message, null)\n}";
    let issues = run_kotlin(src);
    assert!(issues.iter().all(|i| i.rule != "platform-empty-catch"));
}

// ── check_kotlin_channel_issues — thread safety ───────────────────────────

#[test]
fn kotlin_thread_safety_result_success_triggers() {
    let src = "runOnUiThread {\n    result.success(data)\n}";
    let issues = run_kotlin(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-thread-safety");
    assert_eq!(issues[0].line, 1);
}

#[test]
fn kotlin_thread_safety_result_error_triggers() {
    let src = "runOnUiThread {\n    result.error(\"E\", \"msg\", null)\n}";
    let issues = run_kotlin(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-thread-safety");
}

#[test]
fn kotlin_run_on_ui_thread_without_result_call_no_trigger() {
    let src = "runOnUiThread {\n    doSomethingElse()\n}";
    let issues = run_kotlin(src);
    assert!(issues.iter().all(|i| i.rule != "platform-thread-safety"));
}

// ── check_swift_channel_issues — channel naming ───────────────────────────

#[test]
fn swift_channel_naming_no_slash_or_dot_triggers() {
    let src =
        r#"let channel = FlutterMethodChannel(name: "mychannel", binaryMessenger: messenger)"#;
    let issues = run_swift(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-channel-naming");
    assert!(issues[0].message.contains("mychannel"));
}

#[test]
fn swift_channel_naming_with_slash_is_clean() {
    let src =
        r#"let channel = FlutterMethodChannel(name: "com.example/channel", binaryMessenger: m)"#;
    let issues = run_swift(src);
    assert!(issues.iter().all(|i| i.rule != "platform-channel-naming"));
}

#[test]
fn swift_channel_naming_with_dot_is_clean() {
    let src =
        r#"let channel = FlutterMethodChannel(name: "com.example.channel", binaryMessenger: m)"#;
    let issues = run_swift(src);
    assert!(issues.iter().all(|i| i.rule != "platform-channel-naming"));
}

#[test]
fn swift_flutter_method_channel_no_quote_no_trigger() {
    let src = "let channel = FlutterMethodChannel(name: channelName, binaryMessenger: m)";
    let issues = run_swift(src);
    assert!(issues.iter().all(|i| i.rule != "platform-channel-naming"));
}

// ── check_swift_channel_issues — empty catch ──────────────────────────────

#[test]
fn swift_empty_catch_curly_triggers() {
    let src = "} catch {}";
    let issues = run_swift(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-empty-catch");
}

#[test]
fn swift_empty_catch_spaced_curly_triggers() {
    let src = "} catch { }";
    let issues = run_swift(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-empty-catch");
}

#[test]
fn swift_catch_with_flutter_error_no_trigger() {
    // Contains both "catch" and "FlutterError" — should not fire
    let src = "} catch let error as FlutterError { }";
    let issues = run_swift(src);
    assert!(issues.iter().all(|i| i.rule != "platform-empty-catch"));
}

#[test]
fn swift_catch_with_body_no_trigger() {
    let src = "} catch {\n    result(FlutterError(code: \"ERR\", message: e.localizedDescription, details: nil))\n}";
    let issues = run_swift(src);
    assert!(issues.iter().all(|i| i.rule != "platform-empty-catch"));
}

// ── check_swift_channel_issues — thread safety ────────────────────────────

#[test]
fn swift_thread_safety_result_call_triggers() {
    let src = "DispatchQueue.global(qos: .background).async {\n    result(value)\n}";
    let issues = run_swift(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-thread-safety");
    assert_eq!(issues[0].line, 1);
}

#[test]
fn swift_thread_safety_flutter_result_triggers() {
    let src = "DispatchQueue.global().async {\n    let r: FlutterResult = result\n}";
    let issues = run_swift(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule, "platform-thread-safety");
}

#[test]
fn swift_dispatch_global_without_result_no_trigger() {
    let src = "DispatchQueue.global().async {\n    processData()\n}";
    let issues = run_swift(src);
    assert!(issues.iter().all(|i| i.rule != "platform-thread-safety"));
}

// ── analyze_platform_channels (orchestrator) ──────────────────────────────

#[test]
fn orchestrator_empty_dir_returns_no_issues() {
    let root = TempDir::new().unwrap();
    let issues = analyze_platform_channels(root.path());
    assert!(issues.is_empty());
}

#[test]
fn orchestrator_no_android_or_ios_dir_returns_no_issues() {
    let root = TempDir::new().unwrap();
    // Create some unrelated dir
    fs::create_dir_all(root.path().join("lib")).unwrap();
    let issues = analyze_platform_channels(root.path());
    assert!(issues.is_empty());
}

#[test]
fn orchestrator_android_dir_with_bad_naming_kotlin_file() {
    let root = TempDir::new().unwrap();
    let android_dir = root.path().join("android");
    write_file(
        &android_dir,
        "MainActivity.kt",
        r#"val ch = MethodChannel(executor, "badname")"#,
    );
    let issues = analyze_platform_channels(root.path());
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.rule == "platform-channel-naming"));
}

#[test]
fn orchestrator_android_dir_with_java_file() {
    let root = TempDir::new().unwrap();
    let android_dir = root.path().join("android");
    write_file(
        &android_dir,
        "MainActivity.java",
        r#"new MethodChannel(executor, "badchannel");"#,
    );
    let issues = analyze_platform_channels(root.path());
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.rule == "platform-channel-naming"));
}

#[test]
fn orchestrator_ios_dir_with_bad_naming_swift_file() {
    let root = TempDir::new().unwrap();
    let ios_dir = root.path().join("ios");
    write_file(
        &ios_dir,
        "AppDelegate.swift",
        r#"let ch = FlutterMethodChannel(name: "badname", binaryMessenger: m)"#,
    );
    let issues = analyze_platform_channels(root.path());
    assert!(!issues.is_empty());
    assert!(issues.iter().any(|i| i.rule == "platform-channel-naming"));
}

#[test]
fn orchestrator_skips_build_output_and_pods() {
    let root = TempDir::new().unwrap();
    let bad_kt = r#"val ch = MethodChannel(executor, "badname")"#;
    let bad_swift = r#"let ch = FlutterMethodChannel(name: "badname", binaryMessenger: m)"#;
    write_file(root.path(), "android/app/build/generated/Gen.kt", bad_kt);
    write_file(root.path(), "android/.gradle/x/Cache.java", bad_kt);
    write_file(root.path(), "ios/Pods/Vendor/Vendor.swift", bad_swift);
    write_file(
        root.path(),
        "ios/.symlinks/plugins/p/ios/P.swift",
        bad_swift,
    );
    assert!(analyze_platform_channels(root.path()).is_empty());

    write_file(root.path(), "android/app/src/main/kotlin/Main.kt", bad_kt);
    assert_eq!(analyze_platform_channels(root.path()).len(), 1);
}

#[test]
fn orchestrator_ios_dir_ignores_non_swift_files() {
    let root = TempDir::new().unwrap();
    let ios_dir = root.path().join("ios");
    // Write a .m (Objective-C) file — should be ignored
    write_file(
        &ios_dir,
        "AppDelegate.m",
        r#"FlutterMethodChannel* ch = [FlutterMethodChannel channelWithName:@"badname"];"#,
    );
    let issues = analyze_platform_channels(root.path());
    assert!(issues.is_empty());
}

#[test]
fn orchestrator_android_clean_channel_naming_no_issues() {
    let root = TempDir::new().unwrap();
    let android_dir = root.path().join("android");
    write_file(
        &android_dir,
        "MainActivity.kt",
        r#"val ch = MethodChannel(executor, "com.example/channel")"#,
    );
    let issues = analyze_platform_channels(root.path());
    assert!(issues.iter().all(|i| i.rule != "platform-channel-naming"));
}

#[test]
fn orchestrator_both_android_and_ios_collect_from_both() {
    let root = TempDir::new().unwrap();
    let android_dir = root.path().join("android");
    let ios_dir = root.path().join("ios");

    write_file(
        &android_dir,
        "Main.kt",
        r#"val ch = MethodChannel(executor, "badkotlin")"#,
    );
    write_file(
        &ios_dir,
        "App.swift",
        r#"let ch = FlutterMethodChannel(name: "badswift", binaryMessenger: m)"#,
    );
    let issues = analyze_platform_channels(root.path());
    // Should find naming issues from both files
    let naming_issues: Vec<_> = issues
        .iter()
        .filter(|i| i.rule == "platform-channel-naming")
        .collect();
    assert_eq!(naming_issues.len(), 2);
}

#[test]
fn kotlin_multiple_issues_in_one_file() {
    let src = concat!(
        "val ch = MethodChannel(executor, \"badname\")\n",
        "} catch (e: Exception) {}\n",
    );
    let issues = run_kotlin(src);
    assert!(issues.iter().any(|i| i.rule == "platform-channel-naming"));
    assert!(issues.iter().any(|i| i.rule == "platform-empty-catch"));
}

#[test]
fn swift_multiple_issues_in_one_file() {
    let src = concat!(
        "let ch = FlutterMethodChannel(name: \"noformat\", binaryMessenger: m)\n",
        "} catch {}\n",
    );
    let issues = run_swift(src);
    assert!(issues.iter().any(|i| i.rule == "platform-channel-naming"));
    assert!(issues.iter().any(|i| i.rule == "platform-empty-catch"));
}

#[test]
fn kotlin_line_numbers_reported_correctly() {
    let src = "// first line\nval ch = MethodChannel(executor, \"badname\")\n";
    let issues = run_kotlin(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].line, 2);
}

#[test]
fn swift_line_numbers_reported_correctly() {
    let src =
        "// first line\nlet ch = FlutterMethodChannel(name: \"badname\", binaryMessenger: m)\n";
    let issues = run_swift(src);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].line, 2);
}
