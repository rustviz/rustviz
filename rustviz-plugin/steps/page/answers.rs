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
    for (kind, name) in [("arrow", "v[0]"), ("dot", "first")] {
        let result = answer(&doc, kind, "4", name);
        let text = result["items"][0]["text"].as_str().unwrap();
        assert_eq!(
            text,
            "first is assigned a reference into v. Using first keeps v borrowed."
        );
    }
    let lost = answer(&doc, "line", "6", "first");
    assert!(lost["items"][0]["text"]
        .as_str()
        .unwrap()
        .ends_with(". Using first would keep v borrowed."));
    assert!(!page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("Index::index"));
}

#[test]
fn the_two_bracket_pairs_have_their_own_dates_and_underlines() {
    let page = draw("76/two_positions_in_a_row");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = marks(&doc, "arrow")
        .filter(|&m| at(m, "5", "items"))
        .map(|m| (m.attribute("data-rv-to-label").unwrap(), details(m)))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(arrows.len(), 2);
    for (key, who, end, links) in [
        (
            "items[0]",
            "left",
            6,
            json!([[[5, 16, 21]], [[5, 21, 24]], [[5, 8, 12]], [[6, 4, 12]]]),
        ),
        (
            "items[1]",
            "right",
            7,
            json!([[[5, 39, 44]], [[5, 44, 47]], [[5, 30, 35]], [[7, 4, 12]]]),
        ),
    ] {
        assert_eq!(arrows[key]["pieces"], links);
        assert_eq!(
            arrows[key]["items"][0]["text"],
            format!("{who} borrows items immutably through {key}. This borrow ends on L{end}.")
        );
        let result = answer(&doc, "arrow", "5", key);
        assert_eq!(
            result["items"][0]["text"],
            format!("{who} is assigned a reference into items. Using {who} keeps items borrowed.")
        );
    }
    let src = include_str!("../76/two_positions_in_a_row.rs");
    check_insertion(src, 7, "items.push(9);", false, &[("E0502", 7, 5)]);
    check_insertion(src, 8, "items.push(9);", true, &[]);
}

#[test]
fn two_ranges_of_the_same_string_still_require_that_string() {
    let page = draw("76/part_of_text");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let view = answer(&doc, "line", "15", "piece");
    assert_eq!(
        view["items"][0]["text"],
        "piece is an immutable reference to text[..1] or text[1..]."
    );
    let owner = answer(&doc, "line", "15", "text");
    assert_eq!(owner["items"][0]["text"],
        "What text points to is borrowed immutably by piece. This borrow ends on L16. You can read through text, but you can’t write through it or move it here.");
    assert_eq!(
        owner["pieces"],
        json!([
            [[14, 10, 14]],
            [[15, 8, 13]],
            [[15, 32, 37]],
            [[16, 4, 12]],
            [[15, 52, 57]],
            [[15, 28, 32]],
            [[15, 48, 52]]
        ])
    );
}

#[test]
fn copying_an_item_and_passing_a_slice_have_different_results() {
    let page = draw("76/copy_the_number");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(
        answer(&doc, "arrow", "5", "values")["items"][0]["text"],
        "values is borrowed immutably for values[0]. This borrow ends once the element is copied."
    );
    let item: Vec<_> = marks(&doc, "arrow")
        .filter(|&n| at(n, "5", "values[0]"))
        .collect();
    assert_eq!(item.len(), 2);
    for (action, target, words) in [
        ("copy", "n", "Rust copies the value of values[0] into n."),
        (
            "end_borrow",
            "values",
            "Rust has copied the element, so this immutable borrow of values ends here.",
        ),
    ] {
        let arrow = item
            .iter()
            .find(|n| n.attribute("data-rv-event") == Some(action))
            .unwrap();
        assert_eq!(arrow.attribute("data-rv-to-label"), Some(target));
        assert_eq!(details(*arrow)["items"][0]["text"], words);
    }
    let page = draw("76/read_a_range");
    let timeline = page["timeline_panel"].as_str().unwrap();
    assert!(timeline.contains(
        "An immutable reference to text[start..] is passed to show. Using it keeps text borrowed."
    ));
    assert!(timeline.contains("The caller receives an immutable reference to text[..end]."));
    assert!(!timeline.contains("Index::index"));
}

#[test]
fn a_slice_can_supply_a_number_or_a_view() {
    let page = draw("76/bytes_in_a_slice");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, method) in [("5", "len"), ("11", "str::len")] {
        let borrow = answer(&doc, "arrow", row, "line");
        assert_eq!(borrow["items"][0]["text"],
            format!("Rust borrows line immutably through line[..2] for {method}. This borrow ends on L{row}."));
    }
    let src = include_str!("../76/bytes_in_a_slice.rs");
    check_insertion(src, 6, "line.push('!');", true, &[]);
    let page = draw("76/trim_a_slice");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let borrow = answer(&doc, "arrow", "5", "text");
    assert_eq!(
        borrow["pieces"],
        json!([[[5, 15, 19]], [[5, 19, 24]], [[5, 25, 29]], [[6, 4, 12]]])
    );
    assert_eq!(
        borrow["items"][0]["text"],
        "Rust borrows text immutably through text[..2] for trim. This borrow ends on L6."
    );
    let result = answer(&doc, "arrow", "5", "trim");
    assert_eq!(
        result["pieces"],
        json!([[[5, 25, 29]], [[5, 8, 12]], [[5, 15, 24]]])
    );
    let src = include_str!("../76/trim_a_slice.rs");
    check_insertion(src, 6, "text.push('!');", false, &[("E0502", 6, 5)]);
    check_insertion(src, 7, "text.push('!');", true, &[]);
    // The shared reborrow supplies the brackets, whose result goes
    // to trim. The write conflicts with the earlier exclusive loan.
    let parent = answer(&doc, "line", "18", "text");
    assert_eq!(parent["items"][0]["text"],
        "By trim’s signature, using word keeps text borrowed mutably, so you can’t use text here. This borrow ends on L19.");
    check_insertion(src, 19, "text.push('!');", false, &[("E0499", 19, 17)]);
    check_insertion(src, 20, "text.push('!');", true, &[]);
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
