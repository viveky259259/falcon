
//! Helper coverage for AST classification predicates and name extraction.
use super::*;
use crate::parser::{find_descendants_by_kind, DartParser};

fn parse(src: &str) -> tree_sitter::Tree {
    let mut p = DartParser::new().unwrap();
    p.parse(src).unwrap()
}

#[test]
fn classification_predicates_split_class_like_and_function_like() {
    let src = r#"
            class C {}
            enum E { a, b }
            mixin M {}
            extension X on String { void foo() {} }
            int top() => 1;
        "#;
    let tree = parse(src);
    let root = tree.root_node();

    for kind in [
        "class_declaration",
        "enum_declaration",
        "mixin_declaration",
        "extension_declaration",
    ] {
        for n in find_descendants_by_kind(root, kind) {
            assert!(is_class_like(n), "{} should be class-like", kind);
            assert!(is_declaration(n), "{} should be a declaration", kind);
            assert!(!is_function_like(n), "{} should NOT be function-like", kind);
        }
    }

    let fns = find_descendants_by_kind(root, "function_signature");
    assert!(!fns.is_empty(), "expected at least one function_signature");
    for n in fns {
        assert!(is_function_like(n));
        assert!(!is_class_like(n));
    }
}

#[test]
fn get_declaration_name_names_operators_not_their_return_type() {
    let src = "class V {\n\
                     bool operator ==(Object o) => true;\n\
                     int operator [](int i) => i;\n\
                     operator []=(int i, int v) {}\n\
                     V operator -() => this;\n\
                   }";
    let tree = parse(src);
    let root = tree.root_node();
    let names = |kind: &str| -> Vec<&str> {
        find_descendants_by_kind(root, kind)
            .into_iter()
            .filter_map(|n| get_declaration_name(n, src))
            .collect()
    };
    let expected = ["operator ==", "operator []", "operator []=", "operator -"];
    assert_eq!(names("operator_signature"), expected);
    assert_eq!(names("method_signature"), expected);
}

#[test]
fn get_declaration_name_extracts_class_name_and_handles_anonymous() {
    let src = "class Widget {} void main() { { } }";
    let tree = parse(src);
    let root = tree.root_node();

    let class = find_descendants_by_kind(root, "class_declaration")
        .into_iter()
        .next()
        .expect("class_declaration");
    assert_eq!(get_declaration_name(class, src), Some("Widget"));

    // A `block` has no identifier child, so name extraction returns None.
    let blocks = find_descendants_by_kind(root, "block");
    assert!(!blocks.is_empty());
    for b in blocks {
        assert!(get_declaration_name(b, src).is_none());
    }
}

#[test]
fn get_declaration_name_handles_generics_getters_and_methods() {
    let src = "Future<void> main() async {}\n\
                   int add(int a) => a;\n\
                   class W {\n\
                     Widget build(BuildContext c) { return c; }\n\
                     List<int> get items => [];\n\
                     static Stream<T> s<T>() => x;\n\
                     void plain() {}\n\
                   }";
    let tree = parse(src);
    let root = tree.root_node();
    let names = |kind: &str| -> Vec<&str> {
        find_descendants_by_kind(root, kind)
            .into_iter()
            .filter_map(|n| get_declaration_name(n, src))
            .collect()
    };

    assert_eq!(
        names("function_signature"),
        ["main", "add", "build", "s", "plain"]
    );
    assert_eq!(names("method_signature"), ["build", "items", "s", "plain"]);
    assert_eq!(names("getter_signature"), ["items"]);
}

#[test]
fn get_declaration_name_skips_return_types() {
    let src = "dynamic fetch() => null;\nString greet() => 'hi';\nclass C { dynamic m() => 1; }";
    let tree = parse(src);
    let root = tree.root_node();

    let names: Vec<_> = find_descendants_by_kind(root, "function_signature")
        .into_iter()
        .filter_map(|n| get_declaration_name(n, src))
        .collect();
    assert_eq!(names, vec!["fetch", "greet", "m"]);

    let method = find_descendants_by_kind(root, "method_signature")
        .into_iter()
        .next()
        .expect("method_signature");
    assert_eq!(get_declaration_name(method, src), Some("m"));
}

#[test]
fn function_param_and_class_method_helpers_agree_with_grammar() {
    // Two-arg function → two formal parameters.
    let src1 = "int add(int a, int b) => a + b;";
    let tree1 = parse(src1);
    let sig = find_descendants_by_kind(tree1.root_node(), "function_signature")
        .into_iter()
        .next()
        .expect("function_signature");
    assert_eq!(get_function_parameters(sig).len(), 2);

    // `class A` has two methods (`m`, `n`); `field` must NOT be counted.
    let src2 = "class A { void m() {} int n(int x) => x; int field = 0; }";
    let tree2 = parse(src2);
    let class = find_descendants_by_kind(tree2.root_node(), "class_declaration")
        .into_iter()
        .next()
        .unwrap();
    let methods = get_class_methods(class);
    assert!(methods.len() >= 2, "got {}", methods.len());
    for m in methods {
        assert!(is_function_like(m));
    }
}

#[test]
fn signature_names_skip_return_types_and_bodies_are_per_function() {
    let src = "int first() { return 1; }\nString second() { return 'b'; }\n\
                   class C { Widget build(int x) { return x; } }";
    let tree = parse(src);
    let root = tree.root_node();

    let sigs = find_descendants_by_kind(root, "function_signature");
    let names: Vec<_> = sigs
        .iter()
        .map(|s| get_declaration_name(*s, src).unwrap())
        .collect();
    assert_eq!(names, vec!["first", "second", "build"]);

    // Each top-level function finds its own body, not the first one.
    let body = get_function_body(sigs[1]).expect("second body");
    assert_eq!(&src[body.byte_range()], "{ return 'b'; }");

    // A method is named and bodied through its method_signature; the
    // nested function_signature has no body of its own.
    let method = find_descendants_by_kind(root, "method_signature")[0];
    assert_eq!(get_declaration_name(method, src), Some("build"));
    assert!(get_function_body(method).is_some());
    assert!(get_function_body(sigs[2]).is_none());
    assert_eq!(get_function_parameters(inner_signature(method)).len(), 1);
}

#[test]
fn operator_methods_are_named_after_the_operator() {
    let src = "class P { @override bool operator ==(Object other) => true; }";
    let tree = parse(src);
    let method = find_descendants_by_kind(tree.root_node(), "method_signature")[0];
    assert_eq!(get_declaration_name(method, src), Some("operator =="));
}

#[test]
fn constructors_are_named_with_their_constructor_name() {
    let src = "class Q { Q(int a) {} Q.named(int n) {} factory Q.make() { return Q(1); } }";
    let tree = parse(src);
    let names: Vec<_> = find_descendants_by_kind(tree.root_node(), "method_signature")
        .into_iter()
        .map(|m| get_declaration_name(m, src))
        .collect();
    assert_eq!(names, vec![Some("Q"), Some("Q.named"), Some("Q.make")]);
}
