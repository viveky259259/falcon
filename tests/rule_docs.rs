//! Every rule Falcon ships has a page in docs/rules/, and every page there
//! names a rule that exists.

use std::collections::BTreeSet;
use std::path::Path;

fn docs_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/rules")
}

fn documented_rules() -> BTreeSet<String> {
    std::fs::read_dir(docs_dir())
        .expect("docs/rules exists")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "md").then(|| path.file_stem()?.to_str().map(String::from))?
        })
        .collect()
}

#[test]
fn every_rule_has_a_doc_page() {
    let documented = documented_rules();
    let missing: Vec<String> = falcon::rules::all_rule_names()
        .into_iter()
        .filter(|name| !documented.contains(name))
        .collect();
    assert!(
        missing.is_empty(),
        "rules without a docs/rules/<name>.md page: {missing:?}"
    );
}

#[test]
fn every_doc_page_names_a_rule() {
    let rules: BTreeSet<String> = falcon::rules::all_rule_names().into_iter().collect();
    let stray: Vec<String> = documented_rules()
        .into_iter()
        .filter(|name| !rules.contains(name))
        .collect();
    assert!(
        stray.is_empty(),
        "docs/rules pages for unknown rules: {stray:?}"
    );
}

#[test]
fn every_doc_page_starts_with_its_rule_name() {
    for name in documented_rules() {
        let text = std::fs::read_to_string(docs_dir().join(format!("{name}.md"))).unwrap();
        assert!(
            text.starts_with(&format!("# {name}\n")),
            "docs/rules/{name}.md should start with '# {name}'"
        );
    }
}
