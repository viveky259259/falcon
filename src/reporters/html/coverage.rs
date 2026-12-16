//! Test-coverage estimation (source vs test file pairing) and its section.

use super::*;

pub(super) fn detect_project_root(metrics: &[(PathBuf, MetricsResults)]) -> Option<PathBuf> {
    for (path, _) in metrics {
        let path_str = crate::paths::slash(path);
        if let Some(idx) = path_str.find("/lib/") {
            return Some(PathBuf::from(&path_str[..idx]));
        }
    }
    metrics
        .first()
        .and_then(|(p, _)| p.parent().map(|pp| pp.to_path_buf()))
}

pub(super) struct TestCoverageInfo {
    pub(super) source_file: String,
    pub(super) loc: u32,
    pub(super) has_test: bool,
    pub(super) test_file: Option<String>,
}

pub(super) fn scan_test_coverage(metrics: &[(PathBuf, MetricsResults)]) -> Vec<TestCoverageInfo> {
    let project_root = match detect_project_root(metrics) {
        Some(r) => r,
        None => return Vec::new(),
    };

    let test_dir = project_root.join("test");
    let mut test_files: HashSet<String> = HashSet::new();

    if test_dir.is_dir() {
        collect_dart_files(&test_dir, &mut test_files);
    }

    let mut results = Vec::new();

    for (path, result) in metrics {
        let path_str = crate::paths::slash(path);
        let file_name = path
            .file_stem()
            .and_then(|f| f.to_str())
            .unwrap_or("")
            .to_string();
        let display_name = path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("unknown")
            .to_string();

        if file_name.ends_with("_test") || path_str.contains("/test/") {
            continue;
        }

        let test_name = format!("{}_test.dart", file_name);
        let has_test = test_files.iter().any(|t| t.ends_with(&test_name));
        let test_file = if has_test {
            test_files.iter().find(|t| t.ends_with(&test_name)).cloned()
        } else {
            None
        };

        results.push(TestCoverageInfo {
            source_file: display_name,
            loc: result.file_lines_of_code,
            has_test,
            test_file: test_file.map(|t| {
                Path::new(&t)
                    .file_name()
                    .and_then(|f| f.to_str())
                    .unwrap_or("unknown")
                    .to_string()
            }),
        });
    }

    results.sort_by(|a, b| a.has_test.cmp(&b.has_test).then(b.loc.cmp(&a.loc)));
    results
}

pub(super) fn collect_dart_files(dir: &Path, out: &mut HashSet<String>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_dart_files(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("dart") {
                out.insert(path.display().to_string());
            }
        }
    }
}

pub(super) fn test_coverage_section(metrics: &[(PathBuf, MetricsResults)]) -> String {
    let coverage = scan_test_coverage(metrics);
    if coverage.is_empty() {
        return String::new();
    }

    let total_files = coverage.len();
    let tested_files = coverage.iter().filter(|c| c.has_test).count();
    let untested_files = total_files - tested_files;
    let tested_loc: u32 = coverage.iter().filter(|c| c.has_test).map(|c| c.loc).sum();
    let untested_loc: u32 = coverage.iter().filter(|c| !c.has_test).map(|c| c.loc).sum();
    let total_loc = tested_loc + untested_loc;
    let file_pct = if total_files > 0 {
        (tested_files as f64 / total_files as f64 * 100.0) as u32
    } else {
        0
    };
    let loc_pct = if total_loc > 0 {
        (tested_loc as f64 / total_loc as f64 * 100.0) as u32
    } else {
        0
    };

    let (file_color, file_label) = coverage_grade(file_pct);
    let (loc_color, loc_label) = coverage_grade(loc_pct);

    let file_circ = 2.0 * std::f64::consts::PI * 40.0;
    let file_offset = file_circ * (1.0 - file_pct as f64 / 100.0);
    let loc_circ = 2.0 * std::f64::consts::PI * 40.0;
    let loc_offset = loc_circ * (1.0 - loc_pct as f64 / 100.0);

    let mut html = format!(
        r##"<div class="section-card">
  <h3>Test Coverage</h3>
  <p class="section-sub">Source files matched against test files in <code>test/</code> directory</p>

  <div class="coverage-overview">
    <div class="coverage-ring-card">
      <svg viewBox="0 0 100 100" class="coverage-ring">
        <circle cx="50" cy="50" r="40" fill="none" stroke="var(--ring-bg)" stroke-width="6"/>
        <circle cx="50" cy="50" r="40" fill="none" stroke="{fc}" stroke-width="6"
          stroke-dasharray="{fcirc}" stroke-dashoffset="{foff}"
          stroke-linecap="round" transform="rotate(-90 50 50)" class="health-arc"/>
      </svg>
      <div class="coverage-ring-inner">
        <span class="coverage-ring-val" style="color:{fc}">{fpct}%</span>
      </div>
      <div class="coverage-ring-label">File Coverage</div>
      <div class="coverage-ring-detail">{tested} / {total} files</div>
      <span class="coverage-grade" style="color:{fc}">{flabel}</span>
    </div>

    <div class="coverage-ring-card">
      <svg viewBox="0 0 100 100" class="coverage-ring">
        <circle cx="50" cy="50" r="40" fill="none" stroke="var(--ring-bg)" stroke-width="6"/>
        <circle cx="50" cy="50" r="40" fill="none" stroke="{lc}" stroke-width="6"
          stroke-dasharray="{lcirc}" stroke-dashoffset="{loff}"
          stroke-linecap="round" transform="rotate(-90 50 50)" class="health-arc"/>
      </svg>
      <div class="coverage-ring-inner">
        <span class="coverage-ring-val" style="color:{lc}">{lpct}%</span>
      </div>
      <div class="coverage-ring-label">LOC Coverage</div>
      <div class="coverage-ring-detail">{tloc} / {aloc} lines</div>
      <span class="coverage-grade" style="color:{lc}">{llabel}</span>
    </div>

    <div class="coverage-summary-cards">
      <div class="cov-stat"><span class="cov-stat-val cov-green">{tested}</span><span class="cov-stat-label">Tested Files</span></div>
      <div class="cov-stat"><span class="cov-stat-val cov-red">{untested}</span><span class="cov-stat-label">Untested Files</span></div>
      <div class="cov-stat"><span class="cov-stat-val cov-green">{tloc}</span><span class="cov-stat-label">Tested LOC</span></div>
      <div class="cov-stat"><span class="cov-stat-val cov-red">{uloc}</span><span class="cov-stat-label">Untested LOC</span></div>
    </div>
  </div>

  <div class="coverage-bar-visual">
    <div class="cov-bar-header">
      <span>Coverage by Lines of Code</span>
    </div>
    <div class="cov-stacked-bar">
      <div class="cov-stacked-fill cov-fill-tested" style="width:{lpct}%" title="Tested: {tloc} lines ({lpct}%)"></div>
      <div class="cov-stacked-fill cov-fill-untested" style="width:{upct}%" title="Untested: {uloc} lines ({upct}%)"></div>
    </div>
    <div class="cov-bar-legend">
      <span class="cov-legend-item"><span class="legend-dot" style="background:var(--success)"></span>Tested ({lpct}%)</span>
      <span class="cov-legend-item"><span class="legend-dot" style="background:var(--error)"></span>Untested ({upct}%)</span>
    </div>
  </div>

  <details class="coverage-details">
    <summary class="file-summary"><span class="file-name">File-level Coverage Breakdown</span><span class="file-badges"><span class="badge badge-info">{total} files</span></span></summary>
    <table class="data-table"><thead><tr>
      <th>Source File</th><th>LOC</th><th>Status</th><th>Test File</th>
    </tr></thead><tbody>"##,
        fc = file_color,
        fcirc = file_circ,
        foff = file_offset,
        fpct = file_pct,
        tested = tested_files,
        total = total_files,
        flabel = file_label,
        lc = loc_color,
        lcirc = loc_circ,
        loff = loc_offset,
        lpct = loc_pct,
        tloc = tested_loc,
        aloc = total_loc,
        llabel = loc_label,
        untested = untested_files,
        uloc = untested_loc,
        upct = 100u32.saturating_sub(loc_pct),
    );

    for info in &coverage {
        let (status_class, status_label, test_display) = if info.has_test {
            (
                "cov-status-tested",
                "Tested",
                info.test_file.as_deref().unwrap_or("—").to_string(),
            )
        } else {
            ("cov-status-untested", "Untested", "—".to_string())
        };

        html.push_str(&format!(
            r#"<tr><td class="file-cell"><code>{file}</code></td><td>{loc}</td><td><span class="{cls}">{label}</span></td><td class="file-cell"><code>{test}</code></td></tr>"#,
            file = html_escape(&info.source_file),
            loc = info.loc,
            cls = status_class,
            label = status_label,
            test = html_escape(&test_display),
        ));
    }

    html.push_str("</tbody></table></details></div>");
    html
}

pub(super) fn coverage_grade(pct: u32) -> (&'static str, &'static str) {
    match pct {
        80..=100 => ("#10b981", "Excellent"),
        60..=79 => ("#6366f1", "Good"),
        40..=59 => ("#f59e0b", "Fair"),
        20..=39 => ("#f97316", "Poor"),
        _ => ("#ef4444", "Critical"),
    }
}
