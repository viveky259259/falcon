use super::*;

#[test]
fn empty_history_returns_html_doctype() {
    let html = generate_dashboard_html(&[]);
    assert!(
        html.starts_with("<!DOCTYPE html>"),
        "Should start with DOCTYPE"
    );
}

#[test]
fn empty_history_contains_title() {
    let html = generate_dashboard_html(&[]);
    assert!(html.contains("<title>Falcon Dashboard</title>"));
}

#[test]
fn empty_history_shows_zero_snapshots() {
    let html = generate_dashboard_html(&[]);
    assert!(
        html.contains("0 snapshots"),
        "Empty history should show 0 snapshots"
    );
}

#[test]
fn empty_history_shows_placeholder_values() {
    let html = generate_dashboard_html(&[]);
    // All four stat cards should show "--" when there is no data
    let dash_count = html.matches(">--<").count();
    assert!(
        dash_count >= 4,
        "Should have at least 4 '--' placeholders, got {}",
        dash_count
    );
}

#[test]
fn empty_history_timestamp_is_never() {
    let html = generate_dashboard_html(&[]);
    assert!(html.contains("last updated never"));
}

#[test]
fn empty_history_treemap_data_is_empty() {
    let html = generate_dashboard_html(&[]);
    // treemap_data should be empty, so the array literal is []
    assert!(html.contains("const treemapData=[];"));
}

#[test]
fn single_snapshot_commit_hash_in_labels() {
    let s = default_snapshot();
    let html = generate_dashboard_html(&[s]);
    assert!(
        html.contains("\"abc1234\""),
        "Commit hash should appear in chart labels"
    );
}

#[test]
fn single_snapshot_health_score_in_cards() {
    let s = default_snapshot();
    let html = generate_dashboard_html(&[s]);
    // health_score 85.5 → formatted as "86" (format!("{:.0}", 85.5))
    assert!(
        html.contains(">86<"),
        "Rounded health score should appear in health card"
    );
}

#[test]
fn single_snapshot_issue_counts_displayed() {
    let s = default_snapshot();
    let html = generate_dashboard_html(&[s]);
    // total issues = 2+10+5 = 17
    assert!(
        html.contains(">17<"),
        "Total issue count should be rendered"
    );
}

#[test]
fn single_snapshot_file_count_displayed() {
    let s = default_snapshot();
    let html = generate_dashboard_html(&[s]);
    assert!(
        html.contains(">42<"),
        "File count should appear in files card"
    );
}

#[test]
fn single_snapshot_total_lines_displayed() {
    let s = default_snapshot();
    let html = generate_dashboard_html(&[s]);
    assert!(
        html.contains(">3000<"),
        "Total lines should appear in lines card"
    );
}
