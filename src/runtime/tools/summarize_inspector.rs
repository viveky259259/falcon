//! Raw inspector payloads reduced to report data: rebuilds and the widget tree.

use super::*;

#[derive(Debug)]
pub(super) struct RebuildSummary {
    pub(super) total_widgets: usize,
    pub(super) total_rebuilds: u64,
    pub(super) top_widgets: Vec<RebuildEntry>,
    pub(super) stats_enabled: bool,
}

pub(super) fn summarize_rebuilds(raw: &Value) -> RebuildSummary {
    // The inspector returns either {"events": [{"name", "count", "location"}, ...]}
    // or {"data": [...]} depending on Flutter version. Be lenient about shape.
    let entries_array = raw["events"]
        .as_array()
        .or_else(|| raw["data"].as_array())
        .or_else(|| raw["counts"].as_array());

    let mut entries: Vec<RebuildEntry> = Vec::new();
    let mut stats_enabled = false;
    let mut total_rebuilds: u64 = 0;

    if let Some(arr) = entries_array {
        stats_enabled = !arr.is_empty();
        for item in arr {
            let widget = item["name"]
                .as_str()
                .or_else(|| item["widget"].as_str())
                .unwrap_or("<unknown>")
                .to_string();
            let count = item["count"].as_u64().unwrap_or(0);
            total_rebuilds += count;
            let location = item["location"]["file"]
                .as_str()
                .map(|f| {
                    let line = item["location"]["line"].as_i64().unwrap_or(0);
                    format!("{}:{}", f, line)
                })
                .or_else(|| item["location"].as_str().map(String::from));
            entries.push(RebuildEntry {
                widget,
                count,
                location,
            });
        }
    } else if raw.is_object() && raw.get("enabled").is_none() {
        // Fallback: object keyed by widget name → count
        if let Some(obj) = raw.as_object() {
            stats_enabled = !obj.is_empty();
            for (k, v) in obj {
                let count = v.as_u64().unwrap_or(0);
                total_rebuilds += count;
                entries.push(RebuildEntry {
                    widget: k.clone(),
                    count,
                    location: None,
                });
            }
        }
    }

    // Live tracking reports `enabled` explicitly: no rebuilds is not "disabled".
    if let Some(enabled) = raw["enabled"].as_bool() {
        stats_enabled = enabled;
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.count));
    let total_widgets = entries.len();
    entries.truncate(DEFAULT_TOP_HOT_FUNCTIONS_LIMIT);

    RebuildSummary {
        total_widgets,
        total_rebuilds,
        top_widgets: entries,
        stats_enabled,
    }
}

#[derive(Debug)]
pub(super) struct InspectorTreeSummary {
    pub(super) total_nodes: usize,
    pub(super) max_depth: usize,
    pub(super) root: Option<InspectorNode>,
    pub(super) top_widgets: Vec<RebuildEntry>,
}

pub(super) const INSPECTOR_TOP_WIDGETS: usize = 15;

#[derive(Default)]
pub(super) struct InspectorWalk {
    pub(super) total: usize,
    pub(super) max_depth: usize,
    /// widget -> (instances, first creation location)
    pub(super) counts: HashMap<String, (u64, Option<String>)>,
}

pub(super) fn summarize_inspector_tree(tree: &Value) -> InspectorTreeSummary {
    let root_value = inspector_root(tree);

    if root_value.is_null() || !root_value.is_object() {
        return InspectorTreeSummary {
            total_nodes: 0,
            max_depth: 0,
            root: None,
            top_widgets: Vec::new(),
        };
    }

    let mut walk = InspectorWalk::default();
    walk_inspector(root_value, 1, &mut walk);

    let mut top_widgets: Vec<RebuildEntry> = walk
        .counts
        .into_iter()
        .map(|(widget, (count, location))| RebuildEntry {
            widget,
            count,
            location,
        })
        .collect();
    top_widgets.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.widget.cmp(&b.widget)));
    top_widgets.truncate(INSPECTOR_TOP_WIDGETS);

    InspectorTreeSummary {
        total_nodes: walk.total,
        max_depth: walk.max_depth,
        root: summarize_inspector_node(root_value),
        top_widgets,
    }
}

pub(super) fn walk_inspector(node: &Value, depth: usize, walk: &mut InspectorWalk) {
    if !node.is_object() {
        return;
    }
    walk.total += 1;
    if depth > walk.max_depth {
        walk.max_depth = depth;
    }
    if let Some(name) = inspector_widget_name(node) {
        let location = node["creationLocation"]["file"].as_str().map(|file| {
            let line = node["creationLocation"]["line"].as_i64().unwrap_or(0);
            format!("{}:{}", file, line)
        });
        let entry = walk.counts.entry(name.to_string()).or_insert((0, None));
        entry.0 += 1;
        if entry.1.is_none() {
            entry.1 = location;
        }
    }
    if let Some(children) = node["children"].as_array() {
        for child in children {
            walk_inspector(child, depth + 1, walk);
        }
    }
}

pub(super) fn summarize_inspector_node(node: &Value) -> Option<InspectorNode> {
    // Unwrap `{"type": "_extensionType", "result": ...}`; with nothing selected
    // the inner result is null.
    let wrapped = node.get("type").and_then(Value::as_str) == Some("_extensionType");
    let node = if wrapped { &node["result"] } else { node };
    if node.is_null() || !node.is_object() {
        return None;
    }
    let widget = inspector_widget_name(node)
        .unwrap_or("<unknown>")
        .to_string();
    let description = node["description"].as_str().map(String::from);
    let creation_location = node["creationLocation"]["file"]
        .as_str()
        .map(|file| {
            let line = node["creationLocation"]["line"].as_i64().unwrap_or(0);
            format!("{}:{}", file, line)
        })
        .or_else(|| {
            node["createdByLocalProject"]
                .as_bool()
                .filter(|b| *b)
                .and_then(|_| node["creationLocation"].as_str().map(String::from))
        });
    let child_count = node["children"].as_array().map(|c| c.len()).unwrap_or(0);
    Some(InspectorNode {
        widget,
        description,
        creation_location,
        child_count,
    })
}
