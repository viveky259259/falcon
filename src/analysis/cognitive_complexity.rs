use tree_sitter::Node;

/// Calculate cognitive complexity for a function/method node.
/// Unlike cyclomatic complexity, this weights nested structures
/// more heavily and ignores boolean short-circuits.
///
/// Increments (+1 for each):
///   - if, else if, else
///   - for, while, do-while, for-in
///   - catch
///   - switch
///   - break/continue to label
///   - ternary operator
///   - logical sequence change (&&/|| alternation)
///
/// Nesting increment (+1 per nesting level):
///   Applied to if, for, while, do, catch, switch, ternary, lambda
pub fn calculate_cognitive_complexity(node: Node, source: &str) -> u32 {
    let mut complexity = 0;
    if node.kind() == "function_body" {
        // The function's own body is nesting level 0; only nested
        // functions and lambdas add a level.
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            walk_cognitive(child, source, 0, &mut complexity);
        }
    } else {
        walk_cognitive(node, source, 0, &mut complexity);
    }
    complexity
}

fn walk_cognitive(node: Node, source: &str, nesting: u32, complexity: &mut u32) {
    let kind = node.kind();

    let (increment, increases_nesting) = match kind {
        "if_statement" => {
            if is_else_if(node) {
                // Already nested by the parent `if`; `else if` adds a flat +1.
                (1, false)
            } else {
                (1 + nesting, true)
            }
        }
        "for_statement" | "for_in_statement" | "while_statement" | "do_statement" => {
            (1 + nesting, true)
        }
        "catch_clause" => (1 + nesting, true),
        "switch_statement" => (1 + nesting, true),
        "conditional_expression" => (1 + nesting, true),
        "break_statement" | "continue_statement" => {
            // `continue;` has two children (keyword and `;`); only a label
            // makes it a jump that costs complexity.
            let has_label = node.named_child_count() > 0;
            if has_label {
                (1, false)
            } else {
                (0, false)
            }
        }
        // Count each run of like operators once, at the outermost node of a
        // `&&`/`||` chain (inner chain nodes are part of the same sequence).
        "logical_and_expression" | "logical_or_expression" if !is_logical(node.parent()) => {
            let mut ops = Vec::new();
            collect_logical_ops(node, source, &mut ops);
            (count_logical_sequence_changes(&ops), false)
        }
        _ => (0, false),
    };

    *complexity += increment;

    let next_nesting = if increases_nesting {
        nesting + 1
    } else {
        nesting
    };

    // A lambda's `function_expression` wraps its `function_expression_body`;
    // only the body adds a level, so a lambda nests once, not twice.
    let child_nesting = if kind == "function_body" || kind == "function_expression_body" {
        nesting + 1
    } else {
        next_nesting
    };

    // A plain `else` costs +1; an `else if` is charged on the nested `if`.
    let plain_else = kind == "if_statement"
        && node
            .child_by_field_name("alternative")
            .is_some_and(|alt| alt.kind() != "if_statement");

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "else" && plain_else {
            *complexity += 1;
        }
        walk_cognitive(child, source, child_nesting, complexity);
    }
}

/// True for the `if` in `else if`: the `alternative` of its parent `if`.
fn is_else_if(node: Node) -> bool {
    node.parent().is_some_and(|parent| {
        parent.kind() == "if_statement"
            && parent
                .child_by_field_name("alternative")
                .is_some_and(|alt| alt.id() == node.id())
    })
}

fn is_logical(node: Option<Node>) -> bool {
    node.is_some_and(|n| matches!(n.kind(), "logical_and_expression" | "logical_or_expression"))
}

/// The `&&`/`||` tokens of one chain, left to right.
fn collect_logical_ops<'a>(node: Node, source: &'a str, ops: &mut Vec<&'a str>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if is_logical(Some(child)) {
            collect_logical_ops(child, source, ops);
        } else if !child.is_named() {
            let text = &source[child.byte_range()];
            if text == "&&" || text == "||" {
                ops.push(text);
            }
        }
    }
}

fn count_logical_sequence_changes(ops: &[&str]) -> u32 {
    let mut changes = 0u32;
    let mut last_op: Option<&str> = None;
    for op in ops {
        if last_op != Some(op) {
            changes += 1;
        }
        last_op = Some(op);
    }
    changes
}

/// Calculate cognitive complexity for all functions in a file.
pub fn file_cognitive_complexity(root: Node, source: &str) -> Vec<(String, u32, usize)> {
    let mut results = Vec::new();
    collect_function_complexity(root, source, &mut results);
    results
}

fn collect_function_complexity(node: Node, source: &str, results: &mut Vec<(String, u32, usize)>) {
    let kind = node.kind();

    if kind == "function_signature" || kind == "method_signature" {
        let func_name = crate::parser::dart_ast::get_declaration_name(node, source)
            .unwrap_or("anonymous")
            .to_string();
        if let Some(body_node) = crate::parser::dart_ast::get_function_body(node) {
            let complexity = calculate_cognitive_complexity(body_node, source);
            let line = node.start_position().row + 1;
            results.push((func_name, complexity, line));
        }
        return;
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_function_complexity(child, source, results);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::DartParser;

    fn scores(src: &str) -> Vec<(String, u32)> {
        let tree = DartParser::new().unwrap().parse(src).unwrap();
        file_cognitive_complexity(tree.root_node(), src)
            .into_iter()
            .map(|(name, score, _)| (name, score))
            .collect()
    }

    fn pair(name: &str, score: u32) -> (String, u32) {
        (name.to_string(), score)
    }

    #[test]
    fn each_top_level_function_is_scored_from_its_own_body() {
        let src = "void first() {}\nvoid second(bool a) { if (a) {} }\n";
        assert_eq!(scores(src), vec![pair("first", 0), pair("second", 1)]);
    }

    #[test]
    fn methods_are_named_and_function_body_starts_at_nesting_zero() {
        let src = "class C {\n  int m(bool a) {\n    if (a) {\n      return 1;\n    }\n    return 0;\n  }\n}\n";
        assert_eq!(scores(src), vec![pair("m", 1)]);
    }

    #[test]
    fn nested_loops_follow_sonar_increments() {
        let src = r#"
int sumOfPrimes(int max) {
  var total = 0;
  for (var i = 1; i <= max; ++i) {
    for (var j = 2; j < i; ++j) {
      if (i % j == 0) {
        continue;
      }
    }
    total += i;
  }
  return total;
}
"#;
        assert_eq!(scores(src), vec![pair("sumOfPrimes", 6)]);
    }

    #[test]
    fn only_labelled_jumps_add_one() {
        let src = r#"
void f(List<List<int>> m) {
  outer:
  for (final row in m) {
    for (final x in row) {
      if (x < 0) continue outer;
      if (x == 0) break;
    }
  }
}
"#;
        // for +1, for +2, if +3, `continue outer` +1, if +3, `break` +0.
        assert_eq!(scores(src), vec![pair("f", 10)]);
    }

    #[test]
    fn else_if_and_else_each_add_one() {
        let src = r#"
String word(int n) {
  if (n == 1) {
    return 'one';
  } else if (n == 2) {
    return 'two';
  } else {
    return 'many';
  }
}
"#;
        assert_eq!(scores(src), vec![pair("word", 3)]);
    }

    #[test]
    fn logical_operator_sequences_are_counted() {
        let src = "void f(bool a, bool b, bool c) { if (a && b || c) {} }\n\
                   void g(bool a, bool b, bool c) { if (a && b && c) {} }\n";
        assert_eq!(scores(src), vec![pair("f", 3), pair("g", 2)]);
    }

    #[test]
    fn a_lambda_adds_one_nesting_level() {
        let src = "void f(List<int> xs) { xs.forEach((x) { if (x > 0) {} }); }\n";
        assert_eq!(scores(src), vec![pair("f", 2)]);
    }
}
