use crate::config::Severity;
use crate::parser::node_start_line;
use crate::reporters::Issue;
use crate::rules::Rule;
use std::collections::HashSet;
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
        let declared = Declared {
            futures: declared_future_functions(source),
            syncs: declared_sync_functions(source),
        };
        find_unawaited(root, source, file, &mut issues, false, &declared);
        issues
    }
}

/// What this file says about the return types of the functions it declares.
struct Declared {
    /// Declared returning a `Future` or with an `async` body.
    futures: HashSet<String>,
    /// Declared with a non-Future return type and a non-async body.
    syncs: HashSet<String>,
}

/// Words a regex can mistake for a function name: `if (x) {`, `catch (e) {`.
fn is_control_keyword(name: &str) -> bool {
    matches!(name, "if" | "for" | "while" | "switch" | "catch")
}

/// Names of functions and methods this file declares as returning a
/// `Future` or with an `async` body, so calls to them are known futures
/// whatever they are called.
fn declared_future_functions(source: &str) -> HashSet<String> {
    let returns_future =
        regex::Regex::new(r"\bFuture(?:<[^>{;]*>)?\??\s+([A-Za-z_]\w*)\s*\(").expect("valid regex");
    let async_body =
        regex::Regex::new(r"\b([A-Za-z_]\w*)\s*\([^()]*\)\s*async\s*\{").expect("valid regex");
    returns_future
        .captures_iter(source)
        .chain(async_body.captures_iter(source))
        .map(|c| c[1].to_string())
        .filter(|name| !is_control_keyword(name))
        .collect()
}

/// Names of functions and methods this file declares with an explicit
/// non-Future return type and a non-async body (`void initValues() {}`,
/// `int getCount() => 1;`). Calls to them are not futures even when their
/// name looks like one (`init...`, `get...`).
fn declared_sync_functions(source: &str) -> HashSet<String> {
    // `<return type> <name>(<params>)` then `{`, `=>` or `async`; the type
    // may carry one level of nested generics (`Map<String, List<int>>`).
    // Requiring a type word before the name keeps callbacks
    // (`testWidgets('a', (t) {`) and calls out.
    let declaration = regex::Regex::new(
        r"\b([A-Za-z_]\w*(?:<(?:[^<>{};()]|<[^<>{};()]*>)*>)?\??)\s+([A-Za-z_]\w*)\s*\([^()]*\)\s*(async\b|\{|=>)",
    )
    .expect("valid regex");
    declaration
        .captures_iter(source)
        .filter(|c| !c[3].starts_with("async"))
        .filter(|c| !c[1].starts_with("Future") && !is_statement_keyword(&c[1]))
        .map(|c| c[2].to_string())
        .filter(|name| !is_control_keyword(name))
        .collect()
}

/// Words that can precede `name(...) {` without being a return type:
/// `else if (x) {`, `case Foo(x) =>`, `on E catch (e) {`.
fn is_statement_keyword(word: &str) -> bool {
    matches!(
        word,
        "else"
            | "case"
            | "return"
            | "await"
            | "new"
            | "throw"
            | "yield"
            | "const"
            | "final"
            | "var"
            | "in"
            | "is"
            | "as"
            | "do"
            | "on"
    )
}

fn find_unawaited(
    node: Node,
    source: &str,
    file: &Path,
    issues: &mut Vec<Issue>,
    in_await: bool,
    declared: &Declared,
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

        if !in_await
            && !text.starts_with("await ")
            && !text.starts_with("unawaited(")
            && is_future_call(text, declared)
        {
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

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        find_unawaited(child, source, file, issues, in_await, declared);
    }
}

/// Whether the statement `text` drops a Future: it uses the Future API,
/// calls a Future this file declares, or calls a method whose name reads
/// like async I/O and that this file does not declare as sync.
fn is_future_call(text: &str, declared: &Declared) -> bool {
    let trimmed = text.trim_end_matches(';').trim();
    if trimmed.starts_with("super.") {
        return false;
    }
    if uses_future_api(trimmed) || calls_declared_future(text, &declared.futures) {
        return true;
    }
    // The name as declared, leading `_` kept: `_initValues` is declared
    // under that name, not as `initValues`.
    let call_name = trimmed.split('(').next().unwrap_or("");
    let method = call_name.split('.').next_back().unwrap_or(call_name).trim();
    // Declared sync wins over the name guess, unless the same name is also
    // declared as a Future in this file (ambiguous: keep the guess).
    let declared_sync = declared.syncs.contains(method) && !declared.futures.contains(method);
    !declared_sync && has_async_name(trimmed)
}

/// A bare call (`_saveHistory(x);`, `this.load();`) to a function this file
/// declares as returning a Future. A call on another receiver
/// (`_controller.add(1)`, `widget.save()`) may reach a different method
/// with the same name, so it does not count.
fn calls_declared_future(text: &str, declared: &HashSet<String>) -> bool {
    let trimmed = text.trim_end_matches(';').trim();
    if trimmed.contains("=>") || trimmed.contains('=') && !trimmed.contains("==") {
        return false;
    }
    let call_name = trimmed.split('(').next().unwrap_or("").trim();
    let (receiver, method) = match call_name.rsplit_once('.') {
        Some((receiver, method)) => (Some(receiver.trim()), method.trim()),
        None => (None, call_name),
    };
    let own_method = matches!(receiver, None | Some("this"));
    own_method && trimmed.contains('(') && declared.contains(method)
}

#[cfg(test)]
fn is_likely_future_call(text: &str) -> bool {
    is_future_call(
        text,
        &Declared {
            futures: HashSet::new(),
            syncs: HashSet::new(),
        },
    )
}

fn uses_future_api(trimmed: &str) -> bool {
    let future_patterns = [
        "Future.delayed",
        "Future.wait",
        "Future.value",
        ".then(",
        ".whenComplete(",
        ".catchError(",
    ];
    future_patterns.iter().any(|p| trimmed.contains(p))
}

/// The called method's name with any leading `_` removed: private methods
/// (`_saveHistory`) follow the same naming.
fn prefix_method_name(trimmed: &str) -> &str {
    let call_name = trimmed.split('(').next().unwrap_or("");
    let method_name = call_name.split('.').next_back().unwrap_or(call_name);
    method_name.trim_start_matches('_')
}

/// The call's method name starts with an async-sounding verb on a camelCase
/// word boundary (`getUser`, `load`, but not `getter` or `initials`), and is
/// not a `...Sync` variant (`deleteSync`, `existsSync`).
fn has_async_name(trimmed: &str) -> bool {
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
    if !trimmed.contains('(') || trimmed.contains("=>") {
        return false;
    }
    let method_name = prefix_method_name(trimmed);
    if method_name.ends_with("Sync") {
        return false;
    }
    async_method_prefixes.iter().any(|prefix| {
        method_name.strip_prefix(prefix).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_uppercase())
        })
    })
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

    fn lines(issues: &[Issue]) -> Vec<usize> {
        issues.iter().map(|i| i.line).collect()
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

    #[test]
    fn sync_suffixed_names_are_not_futures() {
        assert!(!is_likely_future_call("file.deleteSync();"));
        assert!(!is_likely_future_call("f.readAsStringSync();"));
        assert!(!is_likely_future_call("_getSync();"));
        assert!(is_likely_future_call("file.delete();"));
    }

    #[test]
    fn prefixes_match_only_on_a_camel_case_boundary() {
        assert!(is_likely_future_call("getUser();"));
        assert!(is_likely_future_call("repo.load();"));
        assert!(is_likely_future_call("_postData(x);"));
        assert!(!is_likely_future_call("getter();"));
        assert!(!is_likely_future_call("settings();"));
        assert!(!is_likely_future_call("initials();"));
        assert!(!is_likely_future_call("postpone();"));
    }

    #[test]
    fn declared_sync_functions_override_the_prefix_guess() {
        let issues = check(
            r#"
class C {
  void initValues() {}
  int getCount() => 1;
  Map<String, List<int>> loadTable() { return {}; }
  void run() {
    initValues();
    getCount();
    loadTable();
    fetchUser();
  }
}
"#,
        );
        assert_eq!(lines(&issues), vec![10], "{issues:?}");
    }

    #[test]
    fn private_sync_declarations_override_the_prefix_guess() {
        let issues = check(
            r#"
class C {
  void _initControllers() {}
  void run() {
    _initControllers();
    this._initControllers();
    _loadSettings();
  }
}
"#,
        );
        assert_eq!(lines(&issues), vec![7], "{issues:?}");
    }

    #[test]
    fn sync_declarations_skip_keywords_and_callbacks() {
        let sync = declared_sync_functions(
            r#"
void a() {
  if (x) {} else if (y) {}
  try {} on Exception catch (e) {}
  testWidgets('t', (tester) {});
}
void fetchAsync() async {}
"#,
        );
        assert_eq!(sync, HashSet::from(["a".to_string()]), "{sync:?}");
    }

    #[test]
    fn declared_future_only_matches_own_receiver() {
        let declared = HashSet::from(["add".to_string(), "save".to_string()]);
        assert!(calls_declared_future("add(1);", &declared));
        assert!(calls_declared_future("this.add(1);", &declared));
        assert!(!calls_declared_future("_controller.add(1);", &declared));
        assert!(!calls_declared_future("other.add(1);", &declared));
        assert!(!calls_declared_future("widget.save();", &declared));
    }

    #[test]
    fn acceptance_fixture_has_no_false_positives() {
        let issues = check(
            r#"
import 'dart:async';
import 'dart:io';

class Repo {
  final _controller = StreamController<int>();
  Future<void> add(int x) async {}
  void sync(File f, SendPort p) {
    f.deleteSync();
    _controller.add(1);
    p.send(2);
    initValues();
    getCount();
  }
  void initValues() {}
  int getCount() => 1;
}
class SendPort { void send(Object o) {} }
"#,
        );
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn own_and_undeclared_futures_still_flagged() {
        let issues = check(
            r#"
class Repo {
  final _controller = StreamController<int>();
  Future<void> add(int x) async {}
  void run() {
    add(1);
    this.add(1);
    _controller.add(1);
    fetchUser();
    widget.save();
  }
}
"#,
        );
        assert_eq!(lines(&issues), vec![6, 7, 9, 10], "{issues:?}");
    }
}
