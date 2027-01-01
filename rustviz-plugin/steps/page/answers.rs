//! Check the reasons at the actual marks and the date on either side
//! of a change of permission.
use super::super::{check_edit, check_insertion, checked};
use super::*;

fn answer(doc: &Document<'_>, kind: &str, row: &str, who: &str) -> Value {
    let mut found = marks(doc, kind).filter(|&m| at(m, row, who));
    let mark = found.next().unwrap();
    assert!(found.next().is_none());
    details(mark)
}

#[test]
fn the_owner_on_the_end_is_distinct_from_the_object_of_the_store() {
    let page = draw("62/write_through");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let end = answer(&doc, "arrow", "10", "c");
    assert_eq!(
        end["items"][0]["text"],
        "c isn’t used after L10, so this mutable borrow of a ends here."
    );
    let store = marks(&doc, "dot")
        .find(|&m| {
            at(m, "10", "c")
                && m.attribute("data-tooltip-text")
                    == Some("This value goes into what c points to.")
        })
        .unwrap();
    assert_eq!(details(store)["pieces"], json!([[[10, 5, 6]]]));
}

#[test]
fn only_the_second_reader_was_returned_by_trim() {
    let page = draw("62/two_readers");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let both = answer(&doc, "line", "6", "a");
    assert!(both["items"][0]["text"].as_str().unwrap().starts_with(
        "a is borrowed immutably by d, and by e (from trim). The last of these borrows ends on L8."
    ));
}

#[test]
fn a_subscript_can_keep_its_receiver_borrowed() {
    let page = draw("62/keep_first");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (kind, name) in [("arrow", "Index::index"), ("dot", "first")] {
        let result = answer(&doc, kind, "4", name);
        let text = result["items"][0]["text"].as_str().unwrap();
        assert!(text.ends_with(". Using first keeps v borrowed.") && !text.contains("signature"));
    }
    let lost = answer(&doc, "line", "6", "first");
    assert!(lost["items"][0]["text"]
        .as_str()
        .unwrap()
        .ends_with(". Using first would keep v borrowed."));
    assert!(!page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("By Index::index’s signature"));
}

#[test]
fn the_result_needs_both_whole_inputs_even_with_one_owner() {
    let example = "56/two_positions";
    let page = draw(example);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let result = answer(&doc, "arrow", "12", "label");
    assert_eq!(result["items"][0]["pieces"], json!([1, 2, 3, 4]));
    // label, text, name and (name), including the parentheses.
    assert_eq!(
        result["pieces"],
        json!([
            [[10, 15, 20]],
            [[10, 8, 12]],
            [[10, 21, 25]],
            [[10, 27, 33]]
        ])
    );
    let waiting = answer(&doc, "line", "10", "card");
    assert!(waiting["items"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("card is borrowed immutably by label. This borrow ends on L13."));
    let rows = checked(example);
    let values = &rows[1]["values"]["Ok"];
    assert_eq!(values["shared"]["results"]["11"], json!([2]));
    let held = &super::super::gap(values, 11)[0]["demands"];
    assert_eq!(held.as_array().unwrap().len(), 2);
    for (i, operand) in [7, 8].into_iter().enumerate() {
        assert_eq!(
            held[i]["by"]["Argument"],
            json!({"operand":operand,"call":11})
        );
    }
}

#[test]
fn neither_owner_can_move_before_the_copy_is_printed() {
    let page = draw("56/two_sources");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let src = include_str!("../56/two_sources.rs");
    for who in ["day", "month"] {
        let line = answer(&doc, "line", "11", who);
        assert!(line["items"][0]["text"]
            .as_str()
            .unwrap()
            .contains("line (from title). This borrow ends on L12."));
        assert_eq!(line["pieces"][3], json!([[12, 4, 12]]));
        let edit = format!("let {who} = {who};");
        check_insertion(src, 12, &edit, false, &[("E0505", 12, 10)]);
        check_insertion(src, 13, &edit, true, &[]);
    }
}

#[test]
fn the_child_can_finish_before_the_borrow_of_the_number() {
    let example = "56/next_count";
    let page = draw(example);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let end = |who| {
        answer(&doc, "line", "9", who)["items"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(end("current").contains("by next. This borrow ends on L10."));
    assert!(end("total").contains("current (from slot) and next (from slot)"));
    assert!(end("total").ends_with("This borrow ends on L11."));
    let bodies = checked(example);
    let h = &bodies[1]["values"]["Ok"];
    let src = include_str!("../56/next_count.rs");
    check_edit(
        src,
        h,
        11,
        0,
        "read",
        "let old = total;",
        &[("E0503", 11, 8)],
    );
    check_edit(src, h, 12, 0, "read", "let old = total;", &[]);
}

#[test]
fn the_earlier_write_explains_the_line_even_for_the_second_input() {
    let example = "56/old_label";
    let page = draw(example);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let old = answer(&doc, "line", "9", "label");
    assert_eq!(old["items"][0]["text"],"date was reassigned on L9, so you can’t use label’s old value. By caption’s signature, using that value would keep name and date borrowed.");
    assert_eq!(old["pieces"][5], json!([[9, 4, 8]]));
    let bodies = checked(example);
    let h = &bodies[1]["values"]["Ok"];
    let src = include_str!("../56/old_label.rs");
    check_edit(src, h, 9, 4, "read", "let old = label;", &[]);
    check_edit(
        src,
        h,
        10,
        4,
        "read",
        "let old = label;",
        &[("E0506", 9, 8)],
    );
}
