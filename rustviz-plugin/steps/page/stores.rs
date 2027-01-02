//! A choice can supply the value written through a reference.
use super::*;

fn arrow<'a>(doc: &'a Document<'a>, line: &str, from: &str, to: &str) -> Node<'a, 'a> {
    let mut all = marks(doc, "arrow")
        .filter(|&n| at(n, line, from) && n.attribute("data-rv-to-label") == Some(to));
    let found = all.next().unwrap();
    assert!(all.next().is_none());
    found
}

#[test]
fn a_copy_out_and_a_write_back_use_different_occurrences() {
    let page = draw("78/fill_number");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (from, to, support, start) in [("out", "if result", "2", 34), ("if result", "out", "3", 5)]
    {
        let a = arrow(&doc, "15", from, to);
        assert_eq!(a.attribute("data-rv-ways"), Some(support));
        assert_eq!(a.attribute("data-rv-event"), Some("copy"));
        assert_eq!(
            details(a)["pieces"],
            json!([[[15, start, start + 3]], [[15, 11, 13]]])
        );
    }
    let a = arrow(&doc, "11", "match result", "out");
    assert_eq!(details(a)["pieces"], json!([[[8, 5, 8]], [[8, 11, 16]]]));
}

#[test]
fn the_string_waits_until_the_old_value_is_dropped() {
    let page = draw("78/replace_title");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, name, support) in [("11", "left", "1"), ("12", "right", "2")] {
        let a = arrow(&doc, line, name, "match result");
        assert_eq!(a.attribute("data-rv-event"), Some("move"));
        assert_eq!(a.attribute("data-rv-ways"), Some(support));
        assert_eq!(details(a)["pieces"][1], json!([[10, 11, 16]]));
    }
    let a = arrow(&doc, "13", "match result", "out");
    assert_eq!(a.attribute("data-rv-event"), Some("move"));
    assert_eq!(a.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        details(a)["pieces"],
        json!([[[10, 5, 8]], [[10, 11, 16]], [[8, 20, 25]]])
    );
    assert_eq!(a.attribute("data-tooltip-text"), Some("The old value of title is dropped. Then the result of the match expression moves into title through out."));
}

#[test]
fn a_pointer_assigned_in_the_choice_can_reach_either_object() {
    let page = draw("78/which_target");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, links) in [
        (
            "10",
            json!([[[5, 5, 6]], [[5, 9, 11]], [[3, 13, 14]], [[3, 25, 26]]]),
        ),
        (
            "22",
            json!([[[16, 5, 6]], [[16, 9, 11]], [[14, 19, 20]], [[14, 31, 32]]]),
        ),
    ] {
        let a = arrow(&doc, line, "if result", "p");
        assert_eq!(a.attribute("data-rv-ways"), Some("3"));
        assert_eq!(
            a.attribute("data-tooltip-text"),
            Some("The result of the if expression goes into what p points to (a or b).")
        );
        assert_eq!(details(a)["pieces"], links);
    }
}
