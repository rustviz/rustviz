//! Regression pins for neon1:
//! - ver20 borrow.end checker soundness ("was made" vs "is still live")
//! - ver19 false sentences (P03, P13, P48)
//! - ver20 false sentences (P23, P32, P52, P90)
//! - Astra turn 6 & turn 7 fixes
//! - Chronological dot ordering (Book B06, B09, B13, B16; Ver19 P84)
//! - Qualified verified ranges and mutable-reborrow companions
use super::{Value, render};

fn visible_html(html: &str) -> String {
    let mut tag = false;
    html.chars()
        .filter(|&c| {
            if c == '<' {
                tag = true;
            }
            let shown = !tag;
            if c == '>' {
                tag = false;
            }
            shown
        })
        .collect()
}

fn tooltip_by_id(panel: &Value, id: &str) -> String {
    let doc = roxmltree::Document::parse(panel["timeline_panel"].as_str().unwrap()).unwrap();
    let html = doc
        .descendants()
        .find(|node| node.attribute("data-rv-id") == Some(id))
        .and_then(|node| node.attribute("data-tooltip-text"))
        .unwrap_or_else(|| panic!("missing {id}"));
    visible_html(html)
}

fn all_tooltips(panel: &Value) -> Vec<(String, String)> {
    let doc = roxmltree::Document::parse(panel["timeline_panel"].as_str().unwrap()).unwrap();
    doc.descendants()
        .filter_map(|node| {
            let id = node.attribute("data-rv-id")?;
            let html = node.attribute("data-tooltip-text")?;
            Some((id.to_owned(), visible_html(html)))
        })
        .collect()
}

#[test]
fn ver20_p32_and_p90_use_is_still_live_not_was_made() {
    let p32 = render(
        include_str!("../../../../rustviz-plugin/tests/assign_branch_keeps_ref_1430.rs"),
        true,
        true,
        false,
    );
    let tips32 = all_tooltips(&p32);
    assert!(
        tips32
            .iter()
            .any(|(id, t)| id.contains("L18:") && t.contains("is still live, it ends here")),
        "expected 'is still live, it ends here' on L18"
    );
    assert!(
        !tips32
            .iter()
            .any(|(id, t)| id.contains("L18:") && t.contains("was made, it ends here")),
        "stale 'was made, it ends here' on L18 after earlier release"
    );

    let p90 = render(
        include_str!("../../../../rustviz-plugin/tests/joined_call_histories_1884.rs"),
        true,
        true,
        false,
    );
    let tips90 = all_tooltips(&p90);
    assert!(
        tips90
            .iter()
            .any(|(id, t)| id.contains("L27:") && t.contains("is still live, it ends here")),
        "expected 'is still live, it ends here' on L27"
    );
    assert!(
        !tips90
            .iter()
            .any(|(id, t)| id.contains("L27:") && t.contains("was made, it ends here")),
        "stale 'was made, it ends here' on L27 after earlier release"
    );
}

#[test]
fn ver19_p03_repoint_same_line_and_still_shared() {
    let panel = render(
        include_str!("../../../../rustviz-plugin/tests/repoint_review.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&panel);
    assert!(
        tips.iter().any(|(id, t)| id.contains("L11:")
            && t.contains("before r is reassigned on this line")
            && !t.contains("ends at r's last use here")),
        "expected same-line reassign explanation on L11"
    );
    for (id, t) in tips.iter().filter(|(id, _)| id.contains("L109:")) {
        assert!(
            !t.contains("L109:C9: The borrow checker keeps")
                && !t.contains("L109:C26: The borrow checker keeps")
                && t.matches("The borrow checker keeps s borrowed while held is in use")
                    .count()
                    <= 1,
            "{id}: misattributed or duplicated phase-1 end.remaining line: {t}"
        );
    }
}

#[test]
fn ver19_p13_indexed_retarget_indirect_alias_write() {
    let panel = render(
        include_str!("../../../../rustviz-plugin/tests/p4_indexed_review.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&panel);
    assert!(
        tips.iter().any(|(id, t)| id.contains("L48:")
            && t.contains("The reference slot second is immutably borrowed by the reference stored in p through alias")),
        "expected 'stored in p through alias' on L48"
    );
    assert!(
        tips.iter().any(|(id, t)| id.contains("L49:")
            && t.contains("The write through alias may have changed the reference stored in p")
            && !t.contains("The reference comes through the call to index.")),
        "expected indirect alias change warning on L49 without stale index provenance"
    );
}

#[test]
fn ver19_p48_and_ver20_p52_local_into_iter_and_opaque_return() {
    let p48 = render(
        include_str!("../../../../rustviz-plugin/tests/p4_iterator_storage.rs"),
        true,
        true,
        false,
    );
    let tips48 = all_tooltips(&p48);
    assert!(
        tips48.iter().any(|(id, t)| id.contains("L14:")
            && t.contains("call to `into_iter` for the `for` loop")),
        "expected call to into_iter on L14"
    );
    assert!(
        !tips48.iter().any(|(id, t)| (id.contains("L14:") || id.contains("L17:"))
            && (t.contains("into the `for` loop's iterator")
                || t.contains("into (temporary), the `for` loop's iterator"))),
        "L14/L17 must not claim local into_iter moves into the for loop's iterator"
    );
    assert!(
        !tips48
            .iter()
            .any(|(id, t)| id.contains("L71:") && t.contains("writes to wrapped")),
        "L71 must not claim opaque DerefMut writes to wrapped"
    );

    let p52 = render(
        include_str!("../../../../rustviz-plugin/tests/p4_iterator_review.rs"),
        true,
        true,
        false,
    );
    let tips52 = all_tooltips(&p52);
    assert!(
        !tips52
            .iter()
            .any(|(id, t)| id.contains("L29:") && t.contains("writes to x")),
        "L29 must not claim opaque call return writes to x"
    );
}

#[test]
fn ver20_p23_empty_arm_no_false_restriction_and_downgraded_holder() {
    let panel = render(
        include_str!("../../../../rustviz-plugin/tests/reference_loan_holders_1862.rs"),
        true,
        true,
        false,
    );
    let left_line = tooltip_by_id(&panel, "left@L38-40:line:full_privilege");
    assert!(left_line.contains("It holds no reference here"), "{left_line}");
    assert!(
        !left_line.contains("keeps the data behind first borrowed"),
        "else-arm line must not claim left keeps first borrowed: {left_line}"
    );
    let h_arrow = tooltip_by_id(&panel, "h>a@L13:arrow:mutable_die");
    assert!(h_arrow.contains("keeps a mutable borrow"), "{h_arrow}");
    assert!(!h_arrow.contains("holds a mutable borrow"), "{h_arrow}");
}

#[test]
fn astra_turn6_and_turn7_wording_fixes() {
    // 1. &mut &Cell<i32>: direct assignment forbidden, not "cannot write through **r"
    let cell_src = r#"
use std::cell::Cell;
fn demo() {
    let c = Cell::new(1);
    let r = &mut &c;
    let _ = 0;
    r.set(2);
}
"#;
    let cell_panel = render(cell_src, true, true, false);
    let cell_tips = all_tooltips(&cell_panel);
    assert!(
        cell_tips.iter().any(|(_, t)| t.contains("direct assignment to **r is forbidden")),
        "expected 'direct assignment to **r is forbidden'"
    );
    assert!(
        !cell_tips.iter().any(|(_, t)| t.contains("cannot write through **r")),
        "must not say 'cannot write through **r' for &mut &Cell"
    );

    // 2. FnOnce + Copy closure: never claims "at most once"
    let copy_fn_src = r#"
fn call_twice<F: FnOnce() + Copy>(f: F) {
    f();
    f();
}
fn main() {
    let x = 1;
    call_twice(move || {
        let y = x;
        let _ = y;
    });
}
"#;
    let copy_panel = render(copy_fn_src, true, true, false);
    let copy_tips = all_tooltips(&copy_panel);
    assert!(
        copy_tips
            .iter()
            .any(|(_, t)| t.to_ascii_lowercase().contains("each call consumes one copy")),
        "expected Copy closure wording"
    );
    assert!(
        !copy_tips.iter().any(|(_, t)| t.contains("at most once")),
        "Copy closure must not say 'at most once'"
    );

    // 3. Weak::clone: never assumes live payload
    let weak_src = r#"
use std::rc::Weak;
fn demo() {
    let w1: Weak<String> = Weak::new();
    let w2 = Weak::clone(&w1);
    let _ = (w1, w2);
}
"#;
    let weak_panel = render(weak_src, true, true, false);
    let weak_tips = all_tooltips(&weak_panel);
    assert!(
        weak_tips.iter().any(|(_, t)| t.contains("clones the weak handle without copying the payload")),
        "expected Weak::clone wording"
    );
    assert!(
        !weak_tips.iter().any(|(_, t)| t.contains("pointing to the same value")),
        "Weak::clone must not assume live payload"
    );

    // 4. Replacing a[0] in [String; 2]: drops only replaced element, not every String
    let arr_src = r#"
fn demo() {
    let mut a = [String::from("one"), String::from("two")];
    a[0] = String::from("three");
    println!("{} {}", a[0], a[1]);
}
"#;
    let arr_panel = render(arr_src, true, true, false);
    let arr_tips = all_tooltips(&arr_panel);
    assert!(
        arr_tips.iter().any(|(id, t)| id.contains("L4:")
            && t.contains("The replaced element of a drops its previous value")
            && !t.contains("every String")),
        "replacing a[0] must not claim every String drops"
    );

    // 5. closure_in_one_line_arm_1420: Some(1) and None::<i32> produce identical qualification
    let base_src = include_str!("../../../../rustviz-plugin/tests/closure_in_one_line_arm_1420.rs");
    let alt_src = base_src.replace("let o = Some(1);", "let o: Option<i32> = None;");
    for src in [base_src, alt_src.as_str()] {
        let p = render(src, true, true, false);
        let tip = tooltip_by_id(&p, "v@b7_p2@L19:dot:mutable_lend+mutable_reacquire+closure_body_borrow");
        assert!(
            tip.contains("On the If let path: v's resource is mutably borrowed by c"),
            "missing If let qualifier on Clause 0: {tip}"
        );
    }
}

#[test]
fn chronological_dot_ordering_book_and_corpus() {
    // Book B06 (c15_08_rc_refcell) & B13 (x05_refcell_deref_assign): RefMut write before borrow_mut end
    for src in [
        include_str!("../../../../rustviz-plugin/tests/book/c15_08_rc_refcell.rs"),
        include_str!("../../../../rustviz-plugin/tests/book/x05_refcell_deref_assign.rs"),
    ] {
        let panel = render(src, true, true, false);
        let tips = all_tooltips(&panel);
        let found = tips.iter().any(|(_, t)| {
            if let (Some(w), Some(e)) = (
                t.find("writes through the RefMut guard's mutable reference"),
                t.find("is no longer immutably borrowed"),
            ) {
                assert!(w < e, "RefMut write must precede borrow_mut end: {t}");
                true
            } else {
                false
            }
        });
        assert!(found, "expected RefMut guard write dot");
    }

    // Book B09 (x17_match_arm_fn_call_body): no duplicate bare "resource is moved" before "moved to"
    let b09 = render(
        include_str!("../../../../rustviz-plugin/tests/book/x17_match_arm_fn_call_body.rs"),
        true,
        true,
        false,
    );
    for (id, t) in all_tooltips(&b09) {
        assert!(
            !(t.contains("s's resource is moved.") && t.contains("s's resource is moved to ")),
            "{id}: redundant bare move before specific move: {t}"
        );
    }

    // Book B16 (c8_03_vec_get_match) & Ver19 P84 (match_ref_binding_borrows):
    // println! borrow end must appear BEFORE scope exit.
    for src in [
        include_str!("../../../../rustviz-plugin/tests/book/c8_03_vec_get_match.rs"),
        include_str!("../../../../rustviz-plugin/tests/match_ref_binding_borrows.rs"),
    ] {
        let panel = render(src, true, true, false);
        let tips = all_tooltips(&panel);
        let found = tips.iter().any(|(_, t)| {
            if let (Some(end), Some(scope)) = (
                t.find("This borrow ends when println! returns"),
                t.find("goes out of scope"),
            ) {
                assert!(end < scope, "println! return end must precede scope exit: {t}");
                true
            } else {
                false
            }
        });
        assert!(found, "expected println! return end + scope exit dot");
    }
}
