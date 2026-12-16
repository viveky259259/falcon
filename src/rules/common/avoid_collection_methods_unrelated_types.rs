use crate::config::Severity;
use crate::parser::{dart_ast, find_descendants_by_kind, node_start_line, walk_tree};
use crate::reporters::Issue;
use crate::rules::Rule;
use std::collections::HashMap;
use std::path::Path;
use tree_sitter::Node;

/// Warns when a collection lookup method (`contains`, `remove`, `indexOf`,
/// `lookup`) is passed a literal whose type can never match the element
/// type, e.g. an `int` literal to a `List<String>`'s `contains`.
///
/// The receiver must be a variable, field or parameter declared in the same
/// file with an explicit element type (`List<String> names`, or an initializer
/// such as `<String>[...]`).
pub struct AvoidCollectionMethodsUnrelatedTypes;

impl Rule for AvoidCollectionMethodsUnrelatedTypes {
    fn name(&self) -> &'static str {
        "avoid-collection-methods-with-unrelated-types"
    }

    fn description(&self) -> &'static str {
        "Avoid using collection methods like contains/remove with arguments of unrelated types."
    }

    fn default_severity(&self) -> Severity {
        Severity::Warning
    }

    fn check(&self, root: Node, source: &str, file: &Path) -> Vec<Issue> {
        let types = declared_collection_types(root, source);
        if types.is_empty() {
            return Vec::new();
        }
        let mut issues = Vec::new();

        walk_tree(root, &mut |node| {
            if node.kind() != "identifier" {
                return;
            }
            let Some(collection) = types
                .get(&source[node.byte_range()])
                .and_then(|t| t.as_ref())
            else {
                return;
            };
            let Some((method, arg)) = lookup_call(node, source) else {
                return;
            };
            let Some(element) = collection.element_for(method) else {
                return;
            };
            let Some(literal) = literal_type(arg, source) else {
                return;
            };
            if is_assignable(literal, element) {
                return;
            }
            issues.push(Issue {
                rule: self.name().to_string(),
                message: format!(
                    "'{}' is called with a {} on a collection of '{}'; it can never match.",
                    method, literal, element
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

/// A collection's declared kind and type arguments, e.g. `Map` `[String, int]`.
#[derive(Clone, PartialEq)]
struct CollectionType<'a> {
    kind: &'a str,
    args: Vec<&'a str>,
}

impl<'a> CollectionType<'a> {
    /// The type the argument of `method` is compared against.
    fn element_for(&self, method: &str) -> Option<&'a str> {
        match (self.kind, method, self.args.as_slice()) {
            ("List" | "Iterable" | "Queue", "contains" | "remove" | "indexOf", [t]) => Some(t),
            ("Set", "contains" | "remove" | "lookup", [t]) => Some(t),
            ("Map", "remove", [k, _]) => Some(k),
            _ => None,
        }
    }
}

/// Variable name → collection type, for every declaration in the file that
/// states one. A name declared again with a different type maps to `None`.
fn declared_collection_types<'a>(
    root: Node,
    source: &'a str,
) -> HashMap<&'a str, Option<CollectionType<'a>>> {
    let mut types: HashMap<&str, Option<CollectionType>> = HashMap::new();
    walk_tree(root, &mut |node| {
        if !matches!(
            node.kind(),
            "formal_parameter" | "declaration" | "initialized_variable_definition"
        ) {
            return;
        }
        let Some(ty) = declared_type(node, source) else {
            return;
        };
        for name in declared_names(node, source) {
            match types.get(name) {
                None => {
                    types.insert(name, Some(ty.clone()));
                }
                Some(Some(prev)) if *prev == ty => {}
                Some(_) => {
                    types.insert(name, None);
                }
            }
        }
    });
    types
}

/// The explicit type of a declaration (`List<int> ids`) or, failing that,
/// the type arguments of its literal initializer (`= <int>[]`).
fn declared_type<'a>(node: Node, source: &'a str) -> Option<CollectionType<'a>> {
    let mut cursor = node.walk();
    let children: Vec<Node> = node.named_children(&mut cursor).collect();
    if let Some(i) = children.iter().position(|c| c.kind() == "type_identifier") {
        let args = children
            .get(i + 1)
            .filter(|a| a.kind() == "type_arguments")?;
        return Some(CollectionType {
            kind: &source[children[i].byte_range()],
            args: type_args(*args, source),
        });
    }
    let literal = children
        .iter()
        .find(|c| matches!(c.kind(), "list_literal" | "set_or_map_literal"))?;
    let args = literal
        .named_child(0)
        .filter(|a| a.kind() == "type_arguments")?;
    let args = type_args(args, source);
    let kind = match (literal.kind(), args.len()) {
        ("list_literal", 1) => "List",
        ("set_or_map_literal", 1) => "Set",
        ("set_or_map_literal", 2) => "Map",
        _ => return None,
    };
    Some(CollectionType { kind, args })
}

/// The comma-separated type arguments inside `<...>`, as text.
fn type_args<'a>(node: Node, source: &'a str) -> Vec<&'a str> {
    let text = source[node.byte_range()]
        .trim_start_matches('<')
        .trim_end_matches('>');
    // Nested generics (`List<Map<K, V>>`) are never one of the primitive
    // element types this rule compares, so a naive split is enough.
    text.split(',').map(str::trim).collect()
}

/// The names a declaration introduces.
fn declared_names<'a>(node: Node, source: &'a str) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "identifier" => names.push(&source[child.byte_range()]),
            "initialized_identifier_list" => {
                for id in find_descendants_by_kind(child, "initialized_identifier") {
                    if let Some(name) = id.named_child(0).filter(|n| n.kind() == "identifier") {
                        names.push(&source[name.byte_range()]);
                    }
                }
            }
            _ => {}
        }
    }
    names
}

/// For `receiver.method(arg)` with `receiver` at `node`, the method name and
/// its single argument.
fn lookup_call<'a, 'b>(node: Node<'b>, source: &'a str) -> Option<(&'a str, Node<'b>)> {
    let member = node
        .next_named_sibling()
        .filter(|s| s.kind() == "selector")?;
    let access = member
        .named_child(0)
        .filter(|a| a.kind() == "unconditional_assignable_selector")?;
    let name = access.named_child(0).filter(|n| n.kind() == "identifier")?;
    let method = &source[name.byte_range()];
    if !matches!(method, "contains" | "remove" | "indexOf" | "lookup") {
        return None;
    }
    let args = dart_ast::call_arguments(node)?;
    if dart_ast::argument_count(args) != 1 {
        return None;
    }
    let arg = args.named_child(0)?.named_child(0)?;
    Some((method, arg))
}

/// `int`, `double`, `String` or `bool` for a literal argument.
fn literal_type(arg: Node, source: &str) -> Option<&'static str> {
    // A literal followed by a selector (`'a'.length`) is not a plain literal.
    if arg.next_named_sibling().is_some() {
        return None;
    }
    match arg.kind() {
        "decimal_integer_literal" | "hex_integer_literal" => Some("int"),
        "decimal_floating_point_literal" => Some("double"),
        "string_literal" => Some("String"),
        _ => match &source[arg.byte_range()] {
            "true" | "false" => Some("bool"),
            _ => None,
        },
    }
}

/// Whether a literal of type `literal` could equal an element of `element`.
/// Element types other than the core value types are given the benefit of
/// the doubt.
fn is_assignable(literal: &str, element: &str) -> bool {
    let element = element.trim_end_matches('?');
    match element {
        "int" | "double" | "String" | "bool" => literal == element,
        "num" => matches!(literal, "int" | "double"),
        _ => true,
    }
}
