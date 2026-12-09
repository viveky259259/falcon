//! What the app showed before a process death and no longer shows after.

use serde::Serialize;

use super::snapshot::Snapshot;

/// One thing present before and missing (or different) after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Lost {
    /// The app came back on another route.
    Route {
        before: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
    /// A text field lost what was typed into it (or is gone).
    Field {
        #[serde(skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        before: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
    /// An on-screen element no longer shown.
    Screen { element: String },
}

/// Route, field values and visible elements present in `before` but not in
/// `after`. Fields are matched by key, else by position among unkeyed
/// fields; empty fields lose nothing. A field's contents are not repeated
/// as a lost screen element.
pub fn lost_state(before: &Snapshot, after: &Snapshot) -> Vec<Lost> {
    let mut lost = Vec::new();
    if let Some(route) = &before.route {
        if after.route.as_ref() != Some(route) {
            lost.push(Lost::Route {
                before: route.clone(),
                after: after.route.clone(),
            });
        }
    }
    let unkeyed_after: Vec<_> = after.fields.iter().filter(|f| f.key.is_none()).collect();
    let mut unkeyed_seen = 0;
    for field in &before.fields {
        let now = match &field.key {
            Some(key) => after
                .fields
                .iter()
                .find(|f| f.key.as_ref() == Some(key))
                .map(|f| f.value.clone()),
            None => {
                let f = unkeyed_after.get(unkeyed_seen).map(|f| f.value.clone());
                unkeyed_seen += 1;
                f
            }
        };
        if field.value.is_empty() || now.as_deref() == Some(field.value.as_str()) {
            continue;
        }
        lost.push(Lost::Field {
            key: field.key.clone(),
            before: field.value.clone(),
            after: now,
        });
    }
    let typed: Vec<&str> = before.fields.iter().map(|f| f.value.as_str()).collect();
    for element in &before.screen {
        let shows_typed_text = typed
            .iter()
            .any(|t| !t.is_empty() && element.contains(&format!("{t:?}")));
        if !after.screen.contains(element) && !shows_typed_text {
            lost.push(Lost::Screen {
                element: element.clone(),
            });
        }
    }
    lost
}

/// `Some(true)` when the app came back on the same route, `None` when the
/// route could not be read before or after.
pub fn route_restored(before: &Snapshot, after: &Snapshot) -> Option<bool> {
    match (&before.route, &after.route) {
        (Some(b), Some(a)) => Some(a == b),
        _ => None,
    }
}
