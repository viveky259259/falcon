use crate::config::Severity;
use crate::parser::{node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

pub struct AvoidDynamic;

impl Rule for AvoidDynamic {
    fn name(&self) -> &'static str {
        "avoid-dynamic"
    }

    fn description(&self) -> &'static str {
        "Avoid using 'dynamic' type. Prefer explicit types for better type safety."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            if node.kind() == "type_identifier"
                && &source[node.byte_range()] == "dynamic"
                && !is_json_map_value(node, source)
            {
                issues.push(Issue {
                    rule: self.name().to_string(),
                    message: "Avoid using 'dynamic' type. Prefer explicit types.".to_string(),
                    severity: self.default_severity(),
                    file: file.to_path_buf(),
                    line: node_start_line(node),
                    column: node.start_position().column + 1,
                });
            }
        });

        issues
    }
}

/// True when `node` is the `dynamic` in `Map<String, dynamic>` (or in the map
/// literal `<String, dynamic>{}`). That is the type `jsonDecode` returns and
/// what `fromJson`/`toJson` take and give, so it is idiomatic Dart rather than
/// a type-safety hole.
///
/// tree-sitter-dart puts the type arguments beside the type name, not under it:
/// `Map<String, dynamic>` is `(type_identifier) (type_arguments (type_identifier)
/// (type_identifier))`. A trailing `?` adds no named node.
fn is_json_map_value(node: Node, source: &str) -> bool {
    let Some(args) = node.parent().filter(|p| p.kind() == "type_arguments") else {
        return false;
    };
    let mut cursor = args.walk();
    let named: Vec<Node> = args.named_children(&mut cursor).collect();
    let [key, value] = named.as_slice() else {
        return false;
    };
    if value.id() != node.id()
        || key.kind() != "type_identifier"
        || &source[key.byte_range()] != "String"
    {
        return false;
    }
    let is_map_type = args
        .prev_named_sibling()
        .is_some_and(|t| t.kind() == "type_identifier" && &source[t.byte_range()] == "Map");
    let is_map_literal = args
        .parent()
        .is_some_and(|p| p.kind() == "set_or_map_literal");
    is_map_type || is_map_literal
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::DartParser;

    /// Lines of the `avoid-dynamic` findings in `source`.
    fn flagged_lines(source: &str) -> Vec<usize> {
        let tree = DartParser::new().unwrap().parse(source).unwrap();
        AvoidDynamic
            .check(tree.root_node(), source, Path::new("a.dart"))
            .iter()
            .map(|i| i.line)
            .collect()
    }

    #[test]
    fn json_map_value_is_not_flagged() {
        let source = r#"
Map<String, dynamic> a;
Map<String, dynamic>? b;
List<Map<String, dynamic>> c;
Map<String, dynamic> toJson() => <String, dynamic>{};
class User {
  factory User.fromJson(Map<String, dynamic> json) => User();
}
void load(String s) {
  final m = jsonDecode(s) as Map<String, dynamic>;
}
core.Map<String, dynamic> d;
"#;
        assert_eq!(flagged_lines(source), Vec::<usize>::new());
    }

    #[test]
    fn other_dynamic_uses_are_still_flagged() {
        let source = r#"
dynamic x;
dynamic foo() => null;
List<dynamic> list;
Map<dynamic, String> byDynamicKey;
Map<int, dynamic> byIntKey;
Map<dynamic, dynamic> both;
Set<dynamic> set;
void f(dynamic arg) {}
"#;
        assert_eq!(flagged_lines(source), vec![2, 3, 4, 5, 6, 7, 7, 8, 9]);
    }

    #[test]
    fn dynamic_nested_inside_a_json_map_value_is_still_flagged() {
        // Only the map's own value slot is exempt: the `dynamic` inside
        // `List<dynamic>` is a list element type and keeps its finding.
        let source = "Map<String, List<dynamic>> e;\n";
        assert_eq!(flagged_lines(source), vec![1]);
    }
}
