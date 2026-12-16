use super::*;

#[test]
fn is_error_start_error_prefix_returns_true() {
    assert!(is_error_start("Error: something went wrong"));
}

#[test]
fn is_error_start_exception_caught_returns_true() {
    assert!(is_error_start("EXCEPTION CAUGHT by framework"));
}

#[test]
fn is_error_start_flutter_error_returns_true() {
    assert!(is_error_start("FlutterError(RenderBox was not laid out)"));
}

#[test]
fn is_error_start_error_tag_returns_true() {
    assert!(is_error_start("[ERROR] some error message"));
}

#[test]
fn is_error_start_normal_line_returns_false() {
    assert!(!is_error_start("I/flutter (12345): normal log output"));
}

#[test]
fn is_error_start_empty_line_returns_false() {
    assert!(!is_error_start(""));
}

#[test]
fn is_error_start_whitespace_line_returns_false() {
    assert!(!is_error_start("   "));
}

#[test]
fn is_error_end_long_bar_returns_true() {
    assert!(is_error_end("═══════════════════════════════════"));
}
