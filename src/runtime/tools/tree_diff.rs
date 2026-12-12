//! Widget tree diff.

use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct TreeDiffEntry {
    pub signature: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeDiffToolReport {
    pub vm_service_uri: String,
    pub isolate_id: String,
    pub settle_secs: u64,
    pub before_nodes: usize,
    pub after_nodes: usize,
    pub added: Vec<TreeDiffEntry>,
    pub removed: Vec<TreeDiffEntry>,
}

/// Stable signature for a widget node: its type plus creation location when
/// available (so identical widget types at different call sites diff
/// independently).
pub(super) fn tree_node_signature(node: &Value) -> String {
    let ty = inspector_widget_name(node).unwrap_or("<unknown>");
    let loc = node["creationLocation"]["file"].as_str().map(|file| {
        let line = node["creationLocation"]["line"].as_i64().unwrap_or(0);
        format!("{file}:{line}")
    });
    let mut signature = match loc {
        Some(loc) => format!("{ty} @ {loc}"),
        None => ty.to_string(),
    };
    // With previews on, text widgets carry their rendered text, so a label or
    // display change (`0` → `Error`) diffs even when no widget type changes.
    if let Some(text) = node["textPreview"].as_str() {
        let mut preview: String = text.chars().take(TEXT_PREVIEW_CHARS).collect();
        if text.chars().count() > TEXT_PREVIEW_CHARS {
            preview.push('…');
        }
        signature.push_str(&format!(" {preview:?}"));
    }
    signature
}

pub(super) const TEXT_PREVIEW_CHARS: usize = 80;

/// The widget name of an inspector node. Real inspector nodes carry the
/// widget in `widgetRuntimeType` and the diagnostics class (for example
/// `_ElementDiagnosticableTreeNode`) in `type`, so a private `type` is skipped.
pub fn inspector_widget_name(node: &Value) -> Option<&str> {
    let ty = node["type"].as_str().filter(|t| !t.starts_with('_'));
    node["widgetRuntimeType"]
        .as_str()
        .or(ty)
        .or_else(|| node["description"].as_str())
        .or_else(|| node["type"].as_str())
}

/// The root node of an inspector reply. The VM Service wraps extension
/// results as `{"type": "_extensionType", "method": ..., "result": {...}}`,
/// so a top-level `type` is not proof that `tree` is itself a node.
pub fn inspector_root(tree: &Value) -> &Value {
    let wrapped = tree.get("type").and_then(Value::as_str) == Some("_extensionType");
    let is_node = !wrapped && (tree.get("type").is_some() || tree.get("children").is_some());
    match tree.get("result") {
        Some(result) if !is_node => result,
        _ => tree,
    }
}

/// Walk a widget-tree summary and count each node signature.
pub fn collect_tree_signatures(tree: &Value) -> std::collections::BTreeMap<String, i64> {
    let root = inspector_root(tree);
    let mut counts = std::collections::BTreeMap::new();
    walk_signatures(root, &mut counts);
    counts
}

pub(super) fn walk_signatures(node: &Value, counts: &mut std::collections::BTreeMap<String, i64>) {
    if !node.is_object() {
        return;
    }
    *counts.entry(tree_node_signature(node)).or_insert(0) += 1;
    if let Some(children) = node["children"].as_array() {
        for child in children {
            walk_signatures(child, counts);
        }
    }
}

/// Diff two signature multisets into added / removed entries (sorted, descending
/// by magnitude). `added` = present-more-after; `removed` = present-more-before.
pub fn diff_tree_signatures(
    before: &std::collections::BTreeMap<String, i64>,
    after: &std::collections::BTreeMap<String, i64>,
) -> (Vec<TreeDiffEntry>, Vec<TreeDiffEntry>) {
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        let delta = after.get(key).copied().unwrap_or(0) - before.get(key).copied().unwrap_or(0);
        if delta > 0 {
            added.push(TreeDiffEntry {
                signature: key.clone(),
                count: delta,
            });
        } else if delta < 0 {
            removed.push(TreeDiffEntry {
                signature: key.clone(),
                count: -delta,
            });
        }
    }
    added.sort_by_key(|e| std::cmp::Reverse(e.count));
    removed.sort_by_key(|e| std::cmp::Reverse(e.count));
    (added, removed)
}

pub async fn collect_tree_diff(
    client: &VmServiceClient,
    vm_service_uri: &str,
    settle: Duration,
) -> Result<TreeDiffToolReport> {
    let wait = async {
        tokio::time::sleep(settle).await;
        Ok(())
    };
    Ok(
        collect_tree_diff_around(client, vm_service_uri, settle, wait)
            .await?
            .0,
    )
}

/// [`collect_tree_diff`] with `between` run after the first snapshot and
/// before the second, e.g. steps that act in the app. Returns its output too.
pub async fn collect_tree_diff_around<T>(
    client: &VmServiceClient,
    vm_service_uri: &str,
    settle: Duration,
    between: impl std::future::Future<Output = Result<T>>,
) -> Result<(TreeDiffToolReport, T)> {
    let before = client
        .get_root_widget_tree_with_text()
        .await
        .unwrap_or(Value::Null);
    let before_counts = collect_tree_signatures(&before);
    let between = between.await?;
    let after = client
        .get_root_widget_tree_with_text()
        .await
        .unwrap_or(Value::Null);
    let after_counts = collect_tree_signatures(&after);

    let before_nodes = before_counts.values().map(|v| *v as usize).sum();
    let after_nodes = after_counts.values().map(|v| *v as usize).sum();
    let (added, removed) = diff_tree_signatures(&before_counts, &after_counts);

    let report = TreeDiffToolReport {
        vm_service_uri: vm_service_uri.to_string(),
        isolate_id: client.isolate_id.clone(),
        settle_secs: settle.as_secs(),
        before_nodes,
        after_nodes,
        added,
        removed,
    };
    Ok((report, between))
}

pub fn print_tree_diff(report: &TreeDiffToolReport) {
    println!("{} {}", "VM Service:".bright_cyan(), report.vm_service_uri);
    println!("{} {}", "Isolate:".bright_cyan(), report.isolate_id);
    println!("{} {}s", "Settle window:".bright_cyan(), report.settle_secs);
    println!(
        "{} {} → {}",
        "Tree nodes:".bright_cyan(),
        report.before_nodes,
        report.after_nodes
    );
    if report.added.is_empty() && report.removed.is_empty() {
        println!("{}", "  No structural change between snapshots.".dimmed());
        return;
    }
    if !report.added.is_empty() {
        println!();
        println!("{}", "Added".green().bold());
        for entry in &report.added {
            println!("  + {} × {}", entry.signature, entry.count);
        }
    }
    if !report.removed.is_empty() {
        println!();
        println!("{}", "Removed".red().bold());
        for entry in &report.removed {
            println!("  - {} × {}", entry.signature, entry.count);
        }
    }
}
