use tree_sitter::Node;

/// Calculates cyclomatic complexity for a function body.
/// CC = 1 + number of decision points (if, for, while, do, case, catch, &&, ||, ?:)
pub fn calculate(node: Node, source: &str) -> u32 {
    let mut complexity = 1u32;
    count_decisions(node, source, &mut complexity);
    complexity
}

fn count_decisions(node: Node, source: &str, complexity: &mut u32) {
    match node.kind() {
        "if_statement" | "for_statement" | "while_statement" | "do_statement" => {
            *complexity += 1;
        }
        "switch_expression_case" | "switch_statement_case" => {
            *complexity += 1;
        }
        "catch_clause" => {
            *complexity += 1;
        }
        "conditional_expression" => {
            *complexity += 1;
        }
        // tree-sitter-dart has dedicated nodes for `&&` and `||`; count one
        // decision per operator token (a chain may hold several).
        "logical_and_expression" | "logical_or_expression" => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if matches!(&source[child.byte_range()], "&&" | "||") && !child.is_named() {
                    *complexity += 1;
                }
            }
        }
        _ => {}
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        count_decisions(child, source, complexity);
    }
}
