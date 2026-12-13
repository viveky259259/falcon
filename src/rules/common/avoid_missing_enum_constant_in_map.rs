use crate::config::Severity;
use crate::parser::{find_descendants_by_kind, node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tree_sitter::Node;

/// Warns when a map literal keyed by an enum's constants, or a `switch`
/// statement over them with no `default`, leaves some constants out.
///
/// Only enums declared in the same file are checked: their constants are
/// known without type resolution.
pub struct AvoidMissingEnumConstantInMap;

impl Rule for AvoidMissingEnumConstantInMap {
    fn name(&self) -> &'static str {
        "avoid-missing-enum-constant-in-map"
    }

    fn description(&self) -> &'static str {
        "Ensure maps keyed by enum values and switch statements on enums cover every constant."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let enums = declared_enums(root, source);
        if enums.is_empty() {
            return Vec::new();
        }
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            let (keys, what) = match node.kind() {
                "set_or_map_literal" => (map_keys(node, source), "Map"),
                "switch_statement" => (switch_cases(node, source), "Switch"),
                _ => return,
            };
            let Some(keys) = keys else { return };
            let Some(missing) = missing_constants(&enums, &keys) else {
                return;
            };
            issues.push(Issue {
                rule: self.name().to_string(),
                message: format!(
                    "{} over enum '{}' is missing {}: {}.",
                    what,
                    missing.0,
                    if missing.1.len() == 1 {
                        "a constant"
                    } else {
                        "constants"
                    },
                    missing.1.join(", ")
                ),
                severity: self.default_severity(),
                file: file.to_path_buf(),
                line: node_start_line(node),
                column: node.start_position().column + 1,
            });
        });

        issues
    }
}

/// Enum name → its constants, for enums declared in this file.
fn declared_enums<'a>(root: Node, source: &'a str) -> HashMap<&'a str, Vec<&'a str>> {
    let mut enums = HashMap::new();
    for decl in find_descendants_by_kind(root, "enum_declaration") {
        let mut cursor = decl.walk();
        let Some(name) = decl
            .named_children(&mut cursor)
            .find(|c| c.kind() == "identifier")
        else {
            continue;
        };
        let constants = find_descendants_by_kind(decl, "enum_constant")
            .into_iter()
            .filter_map(|c| c.named_child(0))
            .filter(|id| id.kind() == "identifier")
            .map(|id| &source[id.byte_range()])
            .collect();
        enums.insert(&source[name.byte_range()], constants);
    }
    enums
}

/// `(Enum, constant)` from text like `Status.ok`.
fn enum_ref(text: &str) -> Option<(&str, &str)> {
    let (ty, constant) = text.trim().split_once('.')?;
    let is_ident = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    (is_ident(ty) && is_ident(constant)).then_some((ty, constant))
}

/// Keys of a map literal, or `None` if any entry is not a plain `key: value`
/// pair (spreads, `if`/`for` elements) or a key is not `Enum.constant`.
fn map_keys<'a>(node: Node, source: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let mut keys = Vec::new();
    let mut cursor = node.walk();
    for entry in node.named_children(&mut cursor) {
        if entry.kind() != "pair" {
            if entry.kind() == "type_arguments" || entry.kind() == "comment" {
                continue;
            }
            return None;
        }
        let mut pair_cursor = entry.walk();
        let colon = entry.children(&mut pair_cursor).find(|c| c.kind() == ":")?;
        keys.push(enum_ref(&source[entry.start_byte()..colon.start_byte()])?);
    }
    Some(keys)
}

/// Case constants of a switch statement, or `None` if it has a `default`, a
/// wildcard, or any case that is not `Enum.constant`.
fn switch_cases<'a>(node: Node, source: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let mut cursor = node.walk();
    let block = node
        .named_children(&mut cursor)
        .find(|c| c.kind() == "switch_block")?;
    let mut keys = Vec::new();
    let mut block_cursor = block.walk();
    for case in block.named_children(&mut block_cursor) {
        match case.kind() {
            "switch_statement_case" => {
                let mut case_cursor = case.walk();
                let pattern = case
                    .named_children(&mut case_cursor)
                    .find(|c| c.kind() == "constant_pattern")?;
                keys.push(enum_ref(&source[pattern.byte_range()])?);
            }
            "comment" => {}
            _ => return None,
        }
    }
    Some(keys)
}

/// The enum and its constants absent from `keys`, when every key names a
/// constant of the same declared enum and at least one is missing.
fn missing_constants<'a>(
    enums: &HashMap<&'a str, Vec<&'a str>>,
    keys: &[(&'a str, &'a str)],
) -> Option<(&'a str, Vec<&'a str>)> {
    let (enum_name, _) = keys.first()?;
    if keys.iter().any(|(ty, _)| ty != enum_name) {
        return None;
    }
    let (name, constants) = enums.get_key_value(enum_name)?;
    let covered: HashSet<&str> = keys.iter().map(|(_, c)| *c).collect();
    let missing: Vec<&str> = constants
        .iter()
        .copied()
        .filter(|c| !covered.contains(c))
        .collect();
    (!missing.is_empty()).then_some((*name, missing))
}
