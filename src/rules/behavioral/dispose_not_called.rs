//! `dispose-not-called` — detect `State` subclasses (and other types that
//! implement a `dispose()` contract) where `dispose()` is missing or never
//! invokes `super.dispose()`.
//!
//! Reliably knowing whether a class extends `State<T>` requires the
//! class-hierarchy resolver — the CST only sees the syntactic
//! `extends`/`with`/`implements` clauses at the local file, not transitive
//! parents declared in other files or generated code.
//!
//! The plain per-file rule hook intentionally remains conservative. The
//! project-aware hook uses the resolver index so it can detect direct and
//! transitive `State` subclasses.

use crate::config::Severity;
use crate::parser::{dart_ast, find_descendants_by_kind};
use crate::reporters::Issue;
use crate::rules::{Rule, RuleContext};
use std::path::Path;
use tree_sitter::Node;

#[derive(Default)]
pub struct DisposeNotCalled;

const DISPOSABLE_TYPES: &[&str] = &[
    "TextEditingController",
    "ScrollController",
    "AnimationController",
    "TabController",
    "FocusNode",
    "PageController",
    "StreamSubscription",
    "Timer",
];

impl Rule for DisposeNotCalled {
    fn name(&self) -> &'static str {
        "dispose-not-called"
    }

    fn description(&self) -> &'static str {
        "Subclasses of State (and other disposable types) must override dispose() and call super.dispose()."
    }

    fn default_severity(&self) -> Severity {
        Severity::Error
    }

    fn check(&self, _root: Node, _source: &str, _file: &Path) -> Vec<Issue> {
        Vec::new()
    }

    fn check_with_context(
        &self,
        root: Node,
        source: &str,
        file: &Path,
        context: &RuleContext<'_>,
    ) -> Vec<Issue> {
        let Some(resolver) = context.resolver else {
            return self.check(root, source, file);
        };

        let mut issues = Vec::new();
        for class_node in find_descendants_by_kind(root, "class_declaration") {
            let Some(class_name) = dart_ast::get_declaration_name(class_node, source) else {
                continue;
            };

            let Some(class) = resolver.resolve_class_name(class_name) else {
                continue;
            };

            if !resolver.is_subtype_of(class, "State") {
                continue;
            }

            let class_text = class_node.utf8_text(source.as_bytes()).unwrap_or("");
            let disposables = disposable_fields(source, class_node);
            if disposables.is_empty() {
                continue;
            }

            if !class.has_method("dispose") {
                for disposable in disposables {
                    issues.push(Issue {
                        rule: self.name().to_string(),
                        message: format!(
                            "{} field in State subclass '{}' requires a dispose() override.",
                            disposable.ty, class.name
                        ),
                        severity: self.default_severity(),
                        file: file.to_path_buf(),
                        line: disposable.line,
                        column: 1,
                    });
                }
                continue;
            }

            // A dispose() that exists but leaves out a field the class created.
            let dispose_body = dispose_body(class_text).unwrap_or("");
            for field in &disposables {
                let Some(name) = &field.name else { continue };
                if created_here(class_text, field, name) && !mentions(dispose_body, name) {
                    issues.push(Issue {
                        rule: self.name().to_string(),
                        message: format!(
                            "{} field '{}' in State subclass '{}' is never disposed in dispose().",
                            field.ty, name, class.name
                        ),
                        severity: self.default_severity(),
                        file: file.to_path_buf(),
                        line: field.line,
                        column: 1,
                    });
                }
            }

            if !class_text.contains("super.dispose()") && !class_text.contains("super.dispose(") {
                issues.push(Issue {
                    rule: self.name().to_string(),
                    message: format!(
                        "State subclass '{}' overrides dispose() but does not call super.dispose().",
                        class.name
                    ),
                    severity: self.default_severity(),
                    file: file.to_path_buf(),
                    line: dispose_line(source, class_node).unwrap_or(class.line),
                    column: 1,
                });
            }
        }

        issues
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DisposableField {
    ty: &'static str,
    line: usize,
    /// The field's name, when the declaration could be read.
    name: Option<String>,
}

/// The name in a field declaration such as
/// `final TextEditingController _memo = TextEditingController();` or
/// `StreamSubscription<int>? _sub;`: the last identifier before `=` or `;`.
fn field_name(line: &str) -> Option<String> {
    let decl = line.split(['=', ';']).next()?.trim();
    let name = decl
        .rsplit(|c: char| c.is_whitespace() || c == '?' || c == '>')
        .next()?
        .trim();
    let valid = !name.is_empty()
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !name.chars().next().is_some_and(|c| c.is_ascii_digit());
    valid.then(|| name.to_string())
}

/// Whether this class creates the object itself (so it must dispose it),
/// rather than receiving it from elsewhere, e.g. `widget.controller`.
fn created_here(class_text: &str, field: &DisposableField, name: &str) -> bool {
    let line = class_text
        .lines()
        .find(|l| l.contains(field.ty) && l.contains(name))
        .unwrap_or("");
    if line.contains(&format!("{}(", field.ty)) || line.contains(&format!("{}.", field.ty)) {
        return true;
    }
    let assigned = regex::Regex::new(&format!(
        r"\b{}\s*=\s*(?:{}[(.<]|[^;]*\.listen\(|Timer[(.])",
        regex::escape(name),
        regex::escape(field.ty)
    ))
    .expect("valid regex");
    assigned.is_match(class_text)
}

/// The body of the class's `dispose()` override.
fn dispose_body(class_text: &str) -> Option<&str> {
    let start = regex::Regex::new(r"void\s+dispose\s*\(\s*\)\s*\{")
        .expect("valid regex")
        .find(class_text)?
        .end();
    let mut depth = 1;
    for (i, c) in class_text[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&class_text[start..start + i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn mentions(body: &str, name: &str) -> bool {
    regex::Regex::new(&format!(r"\b{}\b", regex::escape(name)))
        .expect("valid regex")
        .is_match(body)
}

fn disposable_fields(source: &str, class: Node) -> Vec<DisposableField> {
    let class_start = class.start_position().row;
    let class_end = class.end_position().row;
    let mut fields = Vec::new();

    for (line_idx, line) in source.lines().enumerate() {
        if line_idx < class_start || line_idx > class_end {
            continue;
        }

        let trimmed = line.trim();
        if !looks_like_field(trimmed) {
            continue;
        }

        for ty in DISPOSABLE_TYPES {
            if trimmed.contains(ty) {
                fields.push(DisposableField {
                    ty,
                    line: line_idx + 1,
                    name: field_name(trimmed),
                });
                break;
            }
        }
    }

    fields
}

fn looks_like_field(line: &str) -> bool {
    if line.starts_with("//") || line.contains('(') && line.contains(')') && line.contains('{') {
        return false;
    }

    line.starts_with("final ")
        || line.starts_with("late ")
        || line.starts_with("var ")
        || DISPOSABLE_TYPES.iter().any(|ty| line.starts_with(ty))
}

fn dispose_line(source: &str, class: Node) -> Option<usize> {
    let class_start = class.start_position().row;
    let class_end = class.end_position().row;
    source
        .lines()
        .enumerate()
        .skip(class_start)
        .take(class_end.saturating_sub(class_start) + 1)
        .find_map(|(line_idx, line)| line.contains("dispose(").then_some(line_idx + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::DartParser;
    use crate::resolver::{ResolvedClass, ResolverIndex};
    use std::path::PathBuf;

    #[test]
    fn rule_metadata_is_present() {
        let rule = DisposeNotCalled;
        assert_eq!(rule.name(), "dispose-not-called");
        assert!(!rule.description().is_empty());
        assert!(matches!(rule.default_severity(), Severity::Error));
    }

    #[test]
    fn plain_check_returns_empty_without_resolver_context() {
        let rule = DisposeNotCalled;
        let source = r#"
class _MyWidgetState extends State<MyWidget> {
  final c = TextEditingController();
}
"#;
        let mut parser = DartParser::new().unwrap();
        let tree = parser.parse(source).unwrap();
        let issues = rule.check(tree.root_node(), source, &PathBuf::from("lib/foo.dart"));
        assert!(
            issues.is_empty(),
            "plain per-file hook must wait for resolver context"
        );
    }

    fn check_with_index(source: &str, file: PathBuf, index: &ResolverIndex) -> Vec<Issue> {
        let rule = DisposeNotCalled;
        let mut parser = DartParser::new().unwrap();
        let tree = parser.parse(source).unwrap();
        let resolver = index.resolver_for_file(&file, source);
        let context = RuleContext {
            resolver_index: Some(index),
            resolver: Some(&resolver),
        };
        rule.check_with_context(tree.root_node(), source, &file, &context)
    }

    fn class(name: &str, file: &str, superclass: Option<&str>, methods: &[&str]) -> ResolvedClass {
        ResolvedClass {
            name: name.to_string(),
            file: PathBuf::from(file),
            line: 1,
            superclass: superclass.map(ToString::to_string),
            mixins: Vec::new(),
            interfaces: Vec::new(),
            methods: methods.iter().map(|method| method.to_string()).collect(),
        }
    }

    #[test]
    fn context_flags_state_subclass_missing_dispose() {
        let file = PathBuf::from("lib/screen.dart");
        let index = ResolverIndex::new(vec![class(
            "_ScreenState",
            "lib/screen.dart",
            Some("State"),
            &[],
        )]);
        let issues = check_with_index(
            r#"
class _ScreenState extends State<W> {
  final TextEditingController controller = TextEditingController();
}
"#,
            file,
            &index,
        );

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].rule, "dispose-not-called");
        assert!(issues[0].message.contains("requires a dispose() override"));
    }

    #[test]
    fn context_flags_transitive_state_subclass_missing_dispose() {
        let file = PathBuf::from("lib/screen.dart");
        let index = ResolverIndex::new(vec![
            class("BaseState", "lib/base.dart", Some("State"), &[]),
            class("_ScreenState", "lib/screen.dart", Some("BaseState"), &[]),
        ]);
        let issues = check_with_index(
            r#"
class _ScreenState extends BaseState {
  final TextEditingController controller = TextEditingController();
}
"#,
            file,
            &index,
        );

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].rule, "dispose-not-called");
        assert!(issues[0].message.contains("requires a dispose() override"));
    }

    #[test]
    fn context_flags_dispose_without_super_dispose() {
        let file = PathBuf::from("lib/screen.dart");
        let index = ResolverIndex::new(vec![class(
            "_ScreenState",
            "lib/screen.dart",
            Some("State"),
            &["dispose"],
        )]);
        let issues = check_with_index(
            r#"
class _ScreenState extends State<W> {
  late FocusNode focusNode;

  @override
  void dispose() {
    focusNode.dispose();
  }
}
"#,
            file,
            &index,
        );

        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("does not call super.dispose()"));
    }

    #[test]
    fn context_allows_proper_dispose() {
        let file = PathBuf::from("lib/screen.dart");
        let index = ResolverIndex::new(vec![class(
            "_ScreenState",
            "lib/screen.dart",
            Some("State"),
            &["dispose"],
        )]);
        let issues = check_with_index(
            r#"
class _ScreenState extends State<W> {
  late FocusNode focusNode;

  @override
  void dispose() {
    focusNode.dispose();
    super.dispose();
  }
}
"#,
            file,
            &index,
        );

        assert!(issues.is_empty());
    }

    #[test]
    fn context_flags_a_field_left_out_of_dispose() {
        let file = PathBuf::from("lib/calc.dart");
        let index = ResolverIndex::new(vec![class(
            "_CalcState",
            "lib/calc.dart",
            Some("State"),
            &["dispose"],
        )]);
        let issues = check_with_index(
            r#"
class _CalcState extends State<Calc> {
  final ValueNotifier<String> _display = ValueNotifier('0');
  final TextEditingController _memo = TextEditingController();
  final ScrollController _scroll = ScrollController();
  late final AnimationController _anim;
  StreamSubscription<int>? _sub;
  final TextEditingController external;

  @override
  void initState() {
    super.initState();
    _anim = AnimationController(vsync: this);
    _sub = stream.listen((_) {});
  }

  @override
  void dispose() {
    _display.dispose();
    _scroll.dispose();
    super.dispose();
  }
}
"#,
            file,
            &index,
        );
        let names: Vec<_> = issues.iter().map(|i| i.message.clone()).collect();
        assert_eq!(issues.len(), 3, "{names:?}");
        assert!(names.iter().any(|m| m.contains("'_memo'")));
        assert!(names.iter().any(|m| m.contains("'_anim'")));
        assert!(names.iter().any(|m| m.contains("'_sub'")));
        assert!(!names
            .iter()
            .any(|m| m.contains("'_scroll'") || m.contains("external")));
    }

    #[test]
    fn field_names_are_read_from_declarations() {
        assert_eq!(
            field_name("final TextEditingController _memo = TextEditingController();").as_deref(),
            Some("_memo")
        );
        assert_eq!(
            field_name("StreamSubscription<int>? _sub;").as_deref(),
            Some("_sub")
        );
        assert_eq!(
            field_name("late final AnimationController _anim;").as_deref(),
            Some("_anim")
        );
        assert_eq!(
            field_name("final c = TextEditingController();").as_deref(),
            Some("c")
        );
    }

    fn check(source: &str) -> Vec<Issue> {
        let rule = DisposeNotCalled;
        let mut parser = DartParser::new().unwrap();
        let tree = parser.parse(source).unwrap();
        rule.check(tree.root_node(), source, &PathBuf::from("lib/foo.dart"))
    }

    #[test]
    fn properly_disposed_state_is_not_flagged() {
        // Plain per-file hooks do not have resolver context; the project-aware
        // path below verifies this stays unflagged once context is available.
        let issues = check(
            r#"
class _S extends State<W> {
  final c = TextEditingController();
  @override
  void dispose() {
    c.dispose();
    super.dispose();
  }
}
"#,
        );
        assert!(
            issues.is_empty(),
            "properly disposed State must not be flagged"
        );
    }

    #[test]
    fn state_with_no_disposable_fields_is_not_flagged() {
        // No fields that own resources → no dispose contract to violate.
        let issues = check(
            r#"
class _S extends State<W> {
  int counter = 0;
  String label = 'hi';
}
"#,
        );
        assert!(
            issues.is_empty(),
            "State with no disposable fields must not be flagged"
        );
    }

    #[test]
    fn non_state_class_with_controller_is_not_flagged() {
        // Plain class (not a Flutter State) — out of scope for this rule.
        let issues = check(
            r#"
class MyService {
  final c = TextEditingController();
}
"#,
        );
        assert!(
            issues.is_empty(),
            "non-State class is out of scope for dispose-not-called"
        );
    }

    #[test]
    fn context_ignores_non_state_service_with_disposable_field() {
        let file = PathBuf::from("lib/service.dart");
        let index = ResolverIndex::new(vec![class("MyService", "lib/service.dart", None, &[])]);
        let issues = check_with_index(
            r#"
class MyService {
  final TextEditingController controller = TextEditingController();
}
"#,
            file,
            &index,
        );

        assert!(issues.is_empty());
    }
}
