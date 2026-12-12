
use super::*;
#[test]
fn one_line_joins_and_trims() {
    assert_eq!(
        one_line("(() {\n  final a = 1;\n\n  return a;\n})()"),
        "(() { final a = 1; return a; })()"
    );
}

#[test]
fn element_at_picks_the_numbered_element_and_its_centre() {
    let screen = json!({"elements": [
        {"index": 0, "type": "Text", "label": "Title", "rect": [0.0, 0.0, 100.0, 20.0]},
        {"index": 1, "type": "ElevatedButton", "label": "Save", "rect": [10.0, 40.0, 80.0, 30.0]},
    ]});
    let (widget, centre) = element_at(&screen, 1).unwrap();
    assert_eq!(widget["label"], "Save");
    assert_eq!(centre, [50.0, 55.0]);
    let err = element_at(&screen, 2).unwrap_err().to_string();
    assert!(
        err.contains("out of range") && err.contains("2 element(s)"),
        "{err}"
    );
}

#[test]
fn element_at_refuses_an_element_without_a_rect() {
    let screen = json!({"elements": [{"index": 0, "type": "Text", "label": "Title"}]});
    let err = element_at(&screen, 0).unwrap_err().to_string();
    assert!(err.contains("no position"), "{err}");
}

#[test]
fn finder_rejects_unknown_fields() {
    let err = serde_json::from_value::<Finder>(json!({"txt": "x"})).unwrap_err();
    assert!(err.to_string().contains("unknown field"));
}
