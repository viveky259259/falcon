use super::*;

#[test]
fn detect_network_status_403_is_error_with_auth_fix() {
    let report = make_network_with_request("POST", "https://api.example.com/admin", 403, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    let issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("403"))
        .unwrap();
    assert_eq!(issue.severity, LiveIssueSeverity::Error);
    assert!(issue.suggested_fix.contains("authentication"));
}

#[test]
fn detect_network_status_404_is_warning_with_endpoint_fix() {
    let report = make_network_with_request("GET", "https://api.example.com/missing", 404, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    let issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("404"))
        .unwrap();
    assert_eq!(issue.severity, LiveIssueSeverity::Warning);
    assert!(issue.suggested_fix.contains("endpoint"));
}

#[test]
fn detect_network_status_429_is_error_with_rate_limit_fix() {
    let report = make_network_with_request("GET", "https://api.example.com/data", 429, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    let issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("429"))
        .unwrap();
    assert_eq!(issue.severity, LiveIssueSeverity::Error);
    assert!(issue.suggested_fix.contains("rate-limited"));
}

#[test]
fn detect_network_status_500_is_error_with_server_fix() {
    let report = make_network_with_request("GET", "https://api.example.com/crash", 500, 50.0);
    let issues = detect_network_issues(&report, 1500.0);
    let issue = issues
        .iter()
        .find(|i| i.fingerprint.contains("500"))
        .unwrap();
    assert_eq!(issue.severity, LiveIssueSeverity::Error);
    assert!(issue.suggested_fix.contains("server-side"));
}
