//! Copying what a returned pointer points to can end more than one
//! borrow at that line, even if the number is used again later.
use super::super::{check_edit, check_insertion, checked};
use super::*;

fn page(name: &str, count: usize) -> Value {
    let p = draw(&format!("65/{name}"));
    let inventory = p["inventory"].as_array().unwrap();
    assert_eq!(inventory.len(), count);
    assert!(inventory.iter().all(|f| f["drawn"] == true));
    p
}

#[test]
fn both_borrows_can_end_at_a_single_copy() {
    let s = include_str!("../65/a_score.rs");
    let rows = checked("65/a_score");
    let h = &rows[1]["values"]["Ok"];
    for (slot, edit) in [(0, "a += 1;"), (1, "b += 1;")] {
        check_edit(s, h, 13, slot, "assign", edit, &[("E0506", 13, 12)]);
        check_edit(s, h, 14, slot, "assign", edit, &[]);
    }
    let p = page("a_score", 2);
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut arrows = marks(&d, "arrow").filter(|n| at(*n, "13", "m"));
    let copy = arrows.next().unwrap();
    assert_eq!(
        copy.attribute("data-tooltip-text"),
        Some("What m points to is copied into n.")
    );
    assert_eq!(
        details(copy)["pieces"],
        json!([[[13, 13, 14]], [[13, 8, 9]]])
    );
    for (who, start) in [("a", 19), ("b", 23)] {
        let end = arrows.next().unwrap();
        assert_eq!(end.attribute("data-rv-event"), Some("end_borrow"));
        assert_eq!(end.attribute("data-rv-to-label"), Some(who));
        assert_eq!(
            details(end)["pieces"],
            json!([[[13, 13, 14]], [[12, start, start + 1]]])
        );
    }
    assert!(arrows.next().is_none());
}

#[test]
fn a_pointer_copy_keeps_the_field_borrowed_through_the_calculation() {
    let s = include_str!("../65/saved_reader.rs");
    check_insertion(s, 14, "let card = card;", false, &[("E0505", 14, 12)]);
    check_insertion(s, 15, "let card = card;", true, &[]);
    let p = page("saved_reader", 2);
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let q = marks(&d, "dot")
        .find(|n| {
            at(*n, "14", "q")
                && n.attribute("data-tooltip-text")
                    == Some("What q points to is copied for this calculation.")
        })
        .unwrap();
    assert_eq!(details(q)["pieces"], json!([[[14, 16, 17]]]));
}

#[test]
fn a_push_may_follow_the_element_copy() {
    let s = include_str!("../65/first_copy.rs");
    let rows = checked("65/first_copy");
    let h = &rows[0]["values"]["Ok"];
    check_edit(
        s,
        h,
        5,
        0,
        "exclusive",
        "items.push(7);",
        &[("E0502", 5, 4)],
    );
    check_edit(s, h, 6, 0, "exclusive", "items.push(7);", &[]);
    let p = page("first_copy", 1);
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let copy = marks(&d, "arrow").find(|n| at(*n, "5", "first")).unwrap();
    assert_eq!(
        copy.attribute("data-tooltip-text"),
        Some("What first points to is copied into n.")
    );
}

#[test]
fn a_copy_on_just_one_arm_ends_the_loan_on_that_arm() {
    let s = include_str!("../65/maybe_read.rs");
    check_insertion(s, 10, "score += 1;", false, &[("E0506", 10, 8)]);
    check_insertion(s, 11, "score += 1;", true, &[]);
    let p = page("maybe_read", 2);
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let ends = marks(&d, "arrow")
        .filter(|n| {
            n.attribute("data-rv-event") == Some("end_borrow")
                && n.attribute("data-rv-to-label") == Some("score")
        })
        .map(|n| {
            (
                n.attribute("data-rv-line").unwrap(),
                n.attribute("data-rv-ways").unwrap(),
            )
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(ends, BTreeSet::from([("9", "2"), ("10", "1")]));
}
