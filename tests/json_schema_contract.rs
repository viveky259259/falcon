//! The JSON written by `check`, `review` and `score` must match the published
//! schemas in docs/schemas/, so integrations can rely on the format.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

/// A two-commit project, so `review` has a `HEAD~1` to diff against.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("lib")).unwrap();
    let main = dir.path().join("lib/main.dart");
    std::fs::write(
        &main,
        "class Box {\n  int size(dynamic x) {\n    try { return 1; } catch (e) {}\n    return 2;\n  }\n}\n",
    )
    .unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-qm", "one"]);
    std::fs::write(&main, "class Box {}\nvoid extra(dynamic y) {}\n").unwrap();
    git(dir.path(), &["commit", "-qam", "two"]);
    dir
}

fn falcon_json(dir: &Path, args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_falcon"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "falcon {args:?} did not print JSON ({e}):\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn schema(name: &str) -> jsonschema::JSONSchema {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("docs/schemas/{name}.v1.schema.json"));
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    jsonschema::JSONSchema::options()
        .with_draft(jsonschema::Draft::Draft7)
        .compile(&schema)
        .unwrap()
}

fn assert_valid(name: &str, doc: &Value) {
    let compiled = schema(name);
    let messages: Vec<String> = match compiled.validate(doc) {
        Ok(()) => return,
        Err(errors) => errors
            .map(|e| format!("{} at {}", e, e.instance_path))
            .collect(),
    };
    panic!(
        "{name} output does not match its schema:\n{}",
        messages.join("\n")
    );
}

#[test]
fn check_review_and_score_match_their_schemas() {
    let dir = project();
    let check = falcon_json(dir.path(), &["check", ".", "--format", "json"]);
    let review = falcon_json(dir.path(), &["review", ".", "--format", "json"]);
    let score = falcon_json(dir.path(), &["score", ".", "--json"]);
    assert_valid("analysis", &check);
    assert_valid("review", &review);
    assert_valid("score", &score);
    for (doc, kind) in [(&check, "analysis"), (&review, "review"), (&score, "score")] {
        assert_eq!(doc["schema_version"], 1);
        assert_eq!(doc["kind"], kind);
        assert_eq!(doc["falcon_version"], env!("CARGO_PKG_VERSION"));
    }
    assert!(
        !check["issues"].as_array().unwrap().is_empty(),
        "fixture should produce issues"
    );
}

#[test]
fn schemas_reject_unversioned_or_mislabeled_documents() {
    let dir = project();
    let mut doc = falcon_json(dir.path(), &["check", ".", "--format", "json"]);
    doc.as_object_mut().unwrap().remove("schema_version");
    assert!(
        !schema("analysis").is_valid(&doc),
        "missing schema_version must fail"
    );

    let mut doc = falcon_json(dir.path(), &["score", ".", "--json"]);
    doc["kind"] = Value::from("analysis");
    assert!(!schema("score").is_valid(&doc), "wrong kind must fail");
}
