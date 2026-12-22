//! Test the earliest operation across which a new read would prolong
//! the lender's loan. Probe the exact source binding on both sides.
use super::{draw, probe, replay, Document};

fn crossing(source: &str, item: &str, key: &str, row: usize, error: &str, sentence: &str) {
    let mut lines = source.lines().collect::<Vec<_>>();
    let read = format!("let _ = &({item});");
    lines.insert(row - 1, &read);
    probe(&lines.join("\n"), None);
    lines.swap(row - 1, row);
    probe(&lines.join("\n"), Some(error));
    let svg = draw("holder_crossing", source);
    let doc = Document::parse(&svg).unwrap();
    let id = format!("{key}:line:full_privilege");
    let mark = doc
        .descendants()
        .find(|m| m.attribute("data-rv-id") == Some(id.as_str()))
        .unwrap_or_else(|| panic!("missing {id}"));
    assert_eq!(mark.attribute(replay::TEXT), Some(sentence), "{id}");
    let brief = if sentence.contains("holds a closure.") {
        sentence.split_once(" That ").unwrap().0.to_string()
    } else {
        format!("{}.", sentence.split_once(" across ").unwrap().0)
    };
    assert_eq!(mark.attribute(replay::BRIEF), Some(brief.as_str()), "{id}");
    assert!(
        mark.descendants().any(|e| e.has_tag_name("line")
            && e.attribute("style").is_some_and(|s| s.contains(" 4 4 4"))),
        "{id}"
    );
}

#[test]
fn a_closure_captures_the_slot_used_for_a_reborrow() {
    crossing(include_str!("../../../../rustviz-plugin/tests/alias_d_capture.rs"),
        "change","change@L14-17",15,"E0502",
        "change holds a closure. You can’t use change after longest on L15. That would keep x mutably borrowed across the call.");
}

#[test]
fn the_stored_vector_outlives_its_reassignment_block() {
    crossing(include_str!("../../../../rustviz-plugin/tests/assign_block_reborrow_1486.rs"),
        "v","v@L17-23",18,"E0502",
        "v owns its Vec. You can’t use this value of v after println! on L18. That would keep a mutably borrowed across the call.");
}

#[test]
fn a_new_local_holds_either_break_result() {
    let source = r#"fn consume(x: &mut Vec<String>, y: &mut Vec<String>, flag: bool) {
    let again = &mut *x;
    let items = 'done: loop {
        if flag { break 'done vec![&mut *again]; }
        break 'done vec![&mut *y];
    };
    let mut items = items;
    items[0].push(String::new());
    again.clear();
    y.clear();
}
"#;
    crossing(source,"items","items₂@L8-11",9,"E0499",
        "items₂ from L7 owns its Vec. You can’t use items₂ after clear on L9. That could keep *again mutably borrowed across the call.");
    let renamed = format!("\n{}", source.replace("items", "pointers"));
    crossing(&renamed,"pointers","pointers₂@L9-12",10,"E0499",
        "pointers₂ from L8 owns its Vec. You can’t use pointers₂ after clear on L10. That could keep *again mutably borrowed across the call.");
}

#[test]
fn a_move_uses_the_field_in_the_same_closure_capture() {
    let source = r#"struct Rec { x: String }
fn f(a: Rec, b: Rec, flag: bool) {
    if flag {
        let x = a;
        let read = || x.x.len();
        let x = read();
        drop(x);
    } else {
        let mut x = b;
        let mut write = || x.x.clear();
        write();
        let x = x.x;
        drop(x);
    }
}
"#;
    crossing(source,"write","write@L11-14",12,"E0505",
        "write holds a closure. You can’t use write after the move on L12. That would keep x.x mutably borrowed across the move.");
}

#[test]
fn the_old_value_survives_into_the_replacement_arm() {
    crossing(include_str!("../../../../rustviz-plugin/tests/known_bugs/1677_drop_holder_rhs.rs"),
        "g","g@L27-30",28,"E0502",
        "You can’t use this value of g after clear on L28. That would keep *old immutably borrowed across the call.");
}

#[test]
fn printing_an_indexed_value_borrows_the_container() {
    crossing(include_str!("../../../../rustviz-plugin/tests/rv3_issues/1679_iter_mut_store.rs"),
        "it","it@L7-10",9,"E0502",
        "it owns its IterMut. You can’t use it after println! on L9. That would keep refs mutably borrowed across the call.");
}

#[test]
fn the_other_path_leaves_an_option_empty() {
    crossing(include_str!("../../../../rustviz-plugin/tests/rv3_option_holder_title_1880.rs"),
        "q","q@L51-53",52,"E0502",
        "q holds an Option. You can’t use q after clear on L52. That could keep a immutably borrowed across the call.");
}

#[test]
fn a_push_stores_the_reference_to_the_slot() {
    crossing(include_str!("../../../../rustviz-plugin/tests/stored_ref_var_push_973.rs"),
        "muts","muts@L22-24",23,"E0499",
        "muts owns its Vec. You can’t use muts after push on L23. That would keep m mutably borrowed across the call.");
}

const PUSH: &str = include_str!("../../../../rustviz-plugin/tests/push_mut_refs.rs");

#[test]
fn an_overloaded_compound_assignment_is_a_write() {
    let source = r#"fn main() {
    let mut x = String::new();
    let mut slots = Vec::new();
    slots.push(&mut x);
    println!("{}", slots.len());
    x += "!";
    println!("{x}");
}
"#;
    crossing(source, "slots", "slots@L5-8", 6, "E0499",
        "slots owns its Vec. You can’t use slots after the assignment on L6. That would keep x mutably borrowed across the assignment.");
}

#[test]
fn a_copy_of_the_lender_is_a_read() {
    crossing(&PUSH.replace("x += 1;","let _next = x + 1;"),"slots","slots@L8-11",9,"E0503",
        "slots owns its Vec. You can’t use slots after the read on L9. That would keep x mutably borrowed across the read.");
}

#[test]
fn a_compound_assignment_is_a_write_even_when_rustc_reads_first() {
    for operator in ["+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>="] {
        let src = PUSH.replace("x += 1;", &format!("x {operator} 1;"));
        crossing(&src,"slots","slots@L8-11",9,"E0503",
            "slots owns its Vec. You can’t use slots after the assignment on L9. That would keep x mutably borrowed across the assignment.");
    }
}
