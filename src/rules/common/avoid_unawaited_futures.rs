use crate::config::Severity;
use crate::parser::node_start_line;
use crate::reporters::Issue;
use crate::rules::Rule;
use std::path::Path;
use tree_sitter::Node;

pub struct AvoidUnawaitedFutures;

impl Rule for AvoidUnawaitedFutures {
    fn name(&self) -> &'static str {
        "avoid-unawaited-futures"
    }

    fn description(&self) -> &'static str {
        "Future-returning functions should be awaited. Fire-and-forget calls cause silent failures."
    }

    fn default_severity(&self) -> Severity {
        Severity::Error
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let mut issues = Vec::new();
        let declared = declared_future_functions(source);
        find_unawaited(root, source, file, &mut issues, false, &declared);
        issues
    }
}

/// Names of functions and methods this file declares as returning a
/// `Future` or with an `async` body, so calls to them are known futures
/// whatever they are called.
fn declared_future_functions(source: &str) -> std::collections::HashSet<String> {
    let returns_future =
        regex::Regex::new(r"\bFuture(?:<[^>{;]*>)?\??\s+([A-Za-z_]\w*)\s*\(").expect("valid regex");
    let async_body =
        regex::Regex::new(r"\b([A-Za-z_]\w*)\s*\([^()]*\)\s*async\s*\{").expect("valid regex");
    returns_future
        .captures_iter(source)
        .chain(async_body.captures_iter(source))
        .map(|c| c[1].to_string())
        .filter(|name| !matches!(name.as_str(), "if" | "for" | "while" | "switch" | "catch"))
        .collect()
}

fn find_unawaited(
    node: Node,
    source: &str,
    file: &Path,
    issues: &mut Vec<Issue>,
    in_await: bool,
    declared: &std::collections::HashSet<String>,
) {
    if node.kind() == "await_expression" {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            find_unawaited(child, source, file, issues, true, declared);
        }
        return;
    }

    if node.kind() == "expression_statement" {
        let text = node.utf8_text(source.as_bytes()).unwrap_or("").trim();

        if !in_await && !text.starts_with("await ") && !text.starts_with("unawaited(") {
            let is_future_call =
                is_likely_future_call(text) || calls_declared_future(text, declared);
            if is_future_call {
                issues.push(Issue {
                    rule: "avoid-unawaited-futures".to_string(),
                    message: "Future not awaited — may cause silent failures. Add `await` or wrap in `unawaited()`.".to_string(),
                    severity: Severity::Error,
                    file: file.to_path_buf(),
                    line: node_start_line(node),
                    column: node.start_position().column + 1,
                });
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        find_unawaited(child, source, file, issues, in_await, declared);
    }
}

/// A bare call (`_saveHistory(x);`, `this.load();`) to a function this file
/// declares as returning a Future.
fn calls_declared_future(text: &str, declared: &std::collections::HashSet<String>) -> bool {
    let trimmed = text.trim_end_matches(';').trim();
    if trimmed.contains("=>") || trimmed.contains('=') && !trimmed.contains("==") {
        return false;
    }
    let call_name = trimmed.split('(').next().unwrap_or("");
    let method = call_name.split('.').next_back().unwrap_or(call_name).trim();
    trimmed.contains('(') && declared.contains(method)
}

fn is_likely_future_call(text: &str) -> bool {
    let trimmed = text.trim_end_matches(';').trim();
    // `super.initState()`, `super.dispose()`, ...: lifecycle hooks, never
    // futures, though their names start like `init...`.
    if trimmed.starts_with("super.") {
        return false;
    }

    let future_patterns = [
        "Future.delayed",
        "Future.wait",
        "Future.value",
        ".then(",
        ".whenComplete(",
        ".catchError(",
    ];
    for pattern in &future_patterns {
        if trimmed.contains(pattern) {
            return true;
        }
    }

    let async_method_prefixes = [
        "fetch",
        "load",
        "save",
        "send",
        "post",
        "get",
        "put",
        "delete",
        "upload",
        "download",
        "submit",
        "request",
        "init",
        "connect",
        "disconnect",
        "authenticate",
        "signIn",
        "signOut",
        "navigate",
    ];

    let call_name = trimmed.split('(').next().unwrap_or("");
    let method_name = call_name.split('.').next_back().unwrap_or(call_name);
    // Private methods (`_saveHistory`) follow the same naming.
    let method_name = method_name.trim_start_matches('_');

    for prefix in &async_method_prefixes {
        if method_name.starts_with(prefix) && trimmed.contains('(') && !trimmed.contains("=>") {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod declared_future_tests {
    use super::*;
    use crate::parser::DartParser;
    use std::path::PathBuf;

    fn check(source: &str) -> Vec<Issue> {
        let mut parser = DartParser::new().unwrap();
        let tree = parser.parse(source).unwrap();
        AvoidUnawaitedFutures.check(tree.root_node(), source, &PathBuf::from("lib/a.dart"))
    }

    #[test]
    fn flags_calls_to_futures_declared_in_the_file_from_sync_code() {
        let issues = check(
            r#"
class S {
  Future<void> _saveHistory(String e) async {}
  Future<int> _restore() async => 1;
  void record() async {}
  void onEquals() {
    _saveHistory('x');
    _restore();
    record();
    print('done');
  }
}
"#,
        );
        assert_eq!(issues.len(), 3, "{issues:?}");
    }

    #[test]
    fn handled_or_awaited_calls_are_not_flagged() {
        let issues = check(
            r#"
class S {
  Future<void> _saveHistory(String e) async {}
  Future<void> go() async {
    await _saveHistory('a');
    unawaited(_saveHistory('b'));
    final f = _saveHistory('c');
    await f;
  }
}
"#,
        );
        assert!(issues.is_empty(), "{issues:?}");
    }

    /// A callback's `(tester) async {` must not make the function it is
    /// passed to (`testWidgets`) look like a declared Future.
    #[test]
    fn async_callbacks_do_not_declare_their_caller() {
        let issues = check(
            r#"
void main() {
  testWidgets('a', (tester) async {
    await tester.pump();
  });
  group('b', () {});
}
"#,
        );
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn super_lifecycle_calls_are_not_futures() {
        let issues = check(
            r#"
class _S extends State<W> {
  Future<void> _load() async {}
  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }
}
"#,
        );
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn private_names_use_the_prefix_heuristic() {
        assert!(is_likely_future_call("_loadSettings();"));
        assert!(!is_likely_future_call("_format(x);"));
    }
}
