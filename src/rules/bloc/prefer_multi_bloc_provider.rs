use crate::config::Severity;
use crate::parser::{dart_ast, node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

/// Suggests using MultiBlocProvider when multiple BlocProvider widgets are nested.
pub struct PreferMultiBlocProvider;

impl Rule for PreferMultiBlocProvider {
    fn name(&self) -> &'static str {
        "prefer-multi-bloc-provider"
    }

    fn description(&self) -> &'static str {
        "Use MultiBlocProvider instead of nesting multiple BlocProvider widgets."
    }

    fn default_severity(&self) -> Severity {
        Severity::Info
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            if node.kind() != "identifier" || &source[node.byte_range()] != "BlocProvider" {
                return;
            }
            // Report the outer provider when its `child:` is another
            // BlocProvider. Providers listed in a MultiBlocProvider's
            // `providers:` list are siblings, not nested, and are left alone.
            let Some(args) = dart_ast::call_arguments(node) else {
                return;
            };
            let child_is_provider = dart_ast::named_arguments(args, source)
                .into_iter()
                .filter(|(label, _)| *label == "child")
                .any(|(_, arg)| {
                    arg.named_child(1)
                        .is_some_and(|v| &source[v.byte_range()] == "BlocProvider")
                });
            if child_is_provider {
                issues.push(Issue {
                    rule: self.name().to_string(),
                    message:
                        "Multiple nested BlocProviders detected. Use MultiBlocProvider instead."
                            .to_string(),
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
