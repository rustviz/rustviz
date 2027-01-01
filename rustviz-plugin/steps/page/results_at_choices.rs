//! A call gives one binding its value. The test can still change
//! which uses of that value are reachable.
use super::super::{check_edit, checked};
use super::*;

fn page(name: &str) -> Value {
    let doc = draw(&format!("63/{name}"));
    let records = doc["inventory"].as_array().unwrap();
    assert_eq!(
        records.iter().filter(|r| r["drawn"] == true).count(),
        match name {
            "after_change" => 5,
            "optional_print" => 3,
            _ => 2,
        }
    );
    doc
}

#[test]
fn an_unused_arm_releases_the_argument_before_the_other_use() {
    let page = page("optional_print");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let issue = marks(&doc, "arrow").find(|n| at(*n, "8", "s")).unwrap();
    assert_eq!(issue.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        details(issue)["pieces"],
        json!([[[8, 19, 20]], [[8, 12, 17]], [[8, 8, 9]], [[9, 7, 12]]])
    );
    let text = issue.attribute("data-tooltip-text").unwrap();
    assert!(text.contains("Its result goes to t. The borrow is still active at the test on L9."));
    let line = marks(&doc, "line").find(|n| at(*n, "8", "s")).unwrap();
    assert!(line
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("by t (from first). This borrow ends on L9 or L10."));
    let ways = marks(&doc, "arrow")
        .filter(|n| {
            n.attribute("data-rv-event") == Some("end_borrow")
                && n.attribute("data-rv-to-label") == Some("s")
        })
        .map(|n| {
            (
                n.attribute("data-rv-ways").unwrap(),
                n.attribute("data-rv-line").unwrap(),
            )
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(ways, BTreeSet::from([("1", "10"), ("2", "9")]));
}

#[test]
fn the_middle_arm_discharges_both_inputs_of_the_nested_call() {
    let page = page("one_heading");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (owner, column) in [("day", 24), ("month", 37)] {
        let input = marks(&doc, "arrow").find(|n| at(*n, "8", owner)).unwrap();
        let word = input.attribute("data-tooltip-text").unwrap();
        assert!(word.contains(
            "Its result is passed to title. The borrow is still active at the test on L9."
        ));
        assert_eq!(details(input)["pieces"][3], json!([[9, 10, 11]]));
        let end = marks(&doc, "arrow")
            .find(|n| at(*n, "11", "heading") && n.attribute("data-rv-to-label") == Some(owner))
            .unwrap();
        assert_eq!(end.attribute("data-rv-ways"), Some("2"));
        let p = &details(end)["pieces"];
        assert_eq!(p[1][0][1], column);
        assert_eq!(p[3], json!([[10, 24, 31]]));
        assert_eq!(p[4], json!([[12, 24, 31]]));
    }
}

#[test]
fn the_two_obstacles_to_using_the_result_have_different_owners() {
    let page = page("after_change");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = marks(&doc, "line")
        .find(|n| at(*n, "14", "text") && n.attribute("data-rv-ways") == Some("3"))
        .unwrap();
    assert_eq!(line.attribute("data-tooltip-text"), Some("left may have been borrowed mutably on L11, or right may have been reassigned on L13, so you can’t use text. By label’s signature, using text would keep left and right borrowed."));
    assert_eq!(
        details(line)["pieces"],
        json!([
            [[8, 8, 12]],
            [[8, 15, 20]],
            [[7, 12, 16]],
            [[8, 22, 26]],
            [[11, 13, 21]],
            [[7, 30, 35]],
            [[8, 29, 34]],
            [[13, 8, 13]]
        ])
    );
    let rows = checked("63/after_change");
    let arms = rows[1]["values"]["Ok"].as_array().unwrap();
    let src = include_str!("../63/after_change.rs");
    for way in arms {
        check_edit(
            src,
            &way["value"],
            15,
            3,
            "read",
            "let copy = text;",
            &[("E0502", 11, 8), ("E0506", 13, 8)],
        );
    }
}

#[test]
fn a_read_on_both_ways_is_the_first_obstacle_on_only_one() {
    let page = page("after_change");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut reads = marks(&doc, "dot").filter(|n| at(*n, "29", "score"));
    let read = reads.next().unwrap();
    assert!(reads.next().is_none());
    assert_eq!(read.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        read.attribute("data-tooltip-text"),
        Some("score is read here.")
    );
    assert_eq!(details(read)["pieces"], json!([[[29, 16, 21]]]));
    let loss = marks(&doc, "line").find(|n| at(*n, "29", "p")).unwrap();
    assert_eq!(loss.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        loss.attribute("data-tooltip-text"),
        Some(concat!(
            "score may have been updated on L27. score was read on L29, so you can’t use p. ",
            "By counter’s signature, using p would keep score borrowed."
        ))
    );
    let pieces = details(loss);
    assert_eq!(pieces["pieces"][4], json!([[27, 8, 13]]));
    assert_eq!(pieces["pieces"][5], json!([[29, 16, 21]]));

    let rows = checked("63/after_change");
    let paths = rows[3]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    let left = &paths[0]["value"];
    let right = &paths[1]["value"];
    assert_eq!(
        left["shared"]["references"]["5"]["lost"],
        json!({"Update":13})
    );
    assert_eq!(
        right["shared"]["references"]["5"]["lost"],
        json!({"Read":8})
    );
    let src = include_str!("../63/after_change.rs");
    check_edit(src, left, 27, 0, "read", "let before = score;", &[]);
    check_edit(
        src,
        left,
        29,
        2,
        "through.write",
        "*p = 6;",
        &[("E0503", 27, 24)],
    );
    let moved = &rows[4]["values"]["Ok"][0]["value"];
    check_edit(
        src,
        moved,
        39,
        2,
        "through.write",
        "*p = 6;",
        &[("E0382", 39, 36)],
    );
}

#[test]
fn a_static_caption_does_not_keep_its_argument_to_the_test() {
    let page = page("fixed_caption");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let input = marks(&doc, "arrow").find(|n| at(*n, "8", "s")).unwrap();
    assert_eq!(
        input.attribute("data-tooltip-text"),
        Some("caption borrows s immutably until it returns.")
    );
    assert_eq!(
        details(input)["pieces"],
        json!([[[8, 24, 25]], [[8, 15, 22]]])
    );
    let rows = checked("63/fixed_caption");
    for path in rows[1]["values"]["Ok"].as_array().unwrap() {
        let shared = &path["value"]["shared"];
        assert_eq!(shared["results"]["4"], json!([]));
        assert_eq!(shared["contributing"]["4"], json!([]));
        assert!(shared["carried"].is_null());
    }
}
