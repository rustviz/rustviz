//! Regression pins for cx-rv3-neon2:
//! - Wave 1: tuple-arg &mut->& coercion (Astra turn 6 #3), FnOnce consumption vs bound (Book B03, Ver20 P06)
//! - Wave 2: MIR-keyed chronological ordering (margin notes, folded call chains, qualified scope exits,
//!   arm-scoped bindings, distinct same-row last-uses)
//! - Wave 3: &mut &T slot vs referent (local + field + text_oracle), constant-index disjoint part borrows,
//!   downgraded shared receiver stores / shared-only containers / opaque & conditional iterators
//! - Wave 4: nested arm label preservation, short-circuit &&/|| path labels, let-else/scrutinee transfer
//!   qualifiers, shared-dot inner branch_merge qualification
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
fn wave1_tuple_arg_mut_coerced_to_shared() {
    let src = r#"
fn main() {
    let mut a = 1;
    let mut b = 2;
    let mut v: Vec<(&mut i32, &i32)> = Vec::new();
    v.push((&mut a, &mut b));
    println!("{:?}", v);
}
"#;
    let panel = render(src, true, true, false);
    let tips = all_tooltips(&panel);
    let b_call = tips
        .iter()
        .find(|(id, _)| id.starts_with("b@L6:call:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing b@L6:call in {tips:?}"));
    assert!(
        b_call.contains("A shared reference to b goes into field 1")
            && b_call.contains("push may read through")
            && !b_call.contains("may read or write through"),
        "expected shared coercion for tuple field 1 of b: {b_call}"
    );
    let a_call = tips
        .iter()
        .find(|(id, _)| id.starts_with("a@L6:call:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing a@L6:call in {tips:?}"));
    assert!(
        a_call.contains("A mutable reference to a goes into field 0")
            && a_call.contains("push may read or write through"),
        "expected mutable access for tuple field 0 of a: {a_call}"
    );
}

#[test]
fn wave1_closure_fnonce_consumption_vs_bound() {
    let b03 = render(
        include_str!("../../../../rustviz-plugin/tests/book/c13_04_thread_spawn_move.rs"),
        true,
        true,
        false,
    );
    let tips_b03 = all_tooltips(&b03);
    let frame = tips_b03
        .iter()
        .find(|(id, _)| id.contains("closure_frame"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing closure_frame in {tips_b03:?}"));
    assert!(
        !frame.contains("can be called at most once")
            && frame.contains("The FnOnce bound allows the callee to consume the closure"),
        "Book B03 closure_frame misattributed FnOnce bound to body consumption: {frame}"
    );

    let p06 = render(
        include_str!("../../../../rustviz-plugin/tests/rv3_issues/1704_fnonce_field_and_arg_reassign.rs"),
        true,
        true,
        false,
    );
    let tips_p06 = all_tooltips(&p06);
    assert!(
        !tips_p06
            .iter()
            .any(|(_, t)| t.contains("A FnOnce bound allows")),
        "Box::new without FnOnce bound should not claim FnOnce bound: {tips_p06:?}"
    );
}

#[test]
fn wave2_chronological_order_margin_and_chains() {
    // Book c13_07_into_iter_filter: into_iter -> filter precedes filter -> collect
    let c13_07 = render(
        include_str!("../../../../rustviz-plugin/tests/book/c13_07_into_iter_filter.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&c13_07);
    let collect_logo = tips
        .iter()
        .find(|(id, _)| id.starts_with("collect>caller@L6:fn:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing collect>caller@L6:fn in {tips:?}"));
    let i1 = collect_logo
        .find("returned by shoes.into_iter is passed to filter")
        .unwrap_or_else(|| panic!("missing into_iter->filter in {collect_logo}"));
    let i2 = collect_logo
        .find("returned by filter is passed to collect")
        .unwrap_or_else(|| panic!("missing filter->collect in {collect_logo}"));
    assert!(i1 < i2, "folded chain out of order: {collect_logo}");

    // Book c9_04_question_option: borrow end precedes scope exit on early-return ?
    let c9_04 = render(
        include_str!("../../../../rustviz-plugin/tests/book/c9_04_question_option.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&c9_04);
    let v_dot = tips
        .iter()
        .find(|(id, _)| id.starts_with("v@") && id.contains("@L2:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing v@L2:dot in {tips:?}"));
    let end_i = v_dot
        .find("the shared borrow of the data behind v ends")
        .unwrap_or_else(|| panic!("missing borrow end in {v_dot}"));
    let scope_i = v_dot
        .find("v goes out of scope here")
        .unwrap_or_else(|| panic!("missing scope end in {v_dot}"));
    assert!(end_i < scope_i, "early-return scope precedes borrow end: {v_dot}");

    // Book m_08_early_return_string: returned to caller precedes goes out of scope
    let m08 = render(
        include_str!("../../../../rustviz-plugin/tests/book/m_08_early_return_string.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&m08);
    let s_dot = tips
        .iter()
        .find(|(id, _)| id.starts_with("s@") && id.contains("@L3:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing s@L3:dot in {tips:?}"));
    assert!(
        s_dot.find("s is returned to the caller").unwrap()
            < s_dot.find("s goes out of scope here").unwrap(),
        "return after scope exit: {s_dot}"
    );

    // Ver20 P20 aggregate_hold_end_1941: borrowed by read precedes read no longer borrows
    let p20 = render(
        include_str!("../../../../rustviz-plugin/tests/aggregate_hold_end_1941.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&p20);
    let copy_l155 = tips
        .iter()
        .find(|(id, _)| id.starts_with("copy@") && id.contains("@L155:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing copy@L155:dot in {tips:?}"));
    assert!(
        copy_l155.find("borrowed by read").unwrap()
            < copy_l155.find("read no longer borrows").unwrap(),
        "read no longer borrows preceded borrow start: {copy_l155}"
    );

    // Ver20 P86 vfix14c_nc14_expr_tree_eval: arm incoming Move precedes outgoing Part move
    let p86 = render(
        include_str!("../../../../rustviz-plugin/tests/vfix14c_nc14_expr_tree_eval.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&p86);
    let x_l16 = tips
        .iter()
        .find(|(id, _)| id.starts_with("x@L16:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing x@L16:dot in {tips:?}"));
    assert!(
        x_l16.find("Move from the Neg payload of *inner to x").unwrap()
            < x_l16.find("Part of x's resource (*x) is moved to simplify").unwrap(),
        "outgoing move preceded incoming arm binding: {x_l16}"
    );

    // `?` operand pass precedes early-return `?` scope exit on same dot
    let try_dot = render(
        include_str!("../../../../rustviz-plugin/tests/control_flow_try_1607.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&try_dot);
    let o_l5 = tips
        .iter()
        .find(|(id, _)| id.starts_with("o@L5:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing o@L5:dot in {tips:?}"));
    assert!(
        o_l5.find("passed to the ? operator").unwrap()
            < o_l5.find("o goes out of scope here").unwrap(),
        "? operand pass followed early-return scope exit: {o_l5}"
    );
}

#[test]
fn wave2_distinct_same_row_last_uses() {
    let panel = render(
        include_str!("../../../../rustviz-plugin/tests/repoint_occurrences.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&panel);
    let r_l7 = tips
        .iter()
        .find(|(id, _)| id.starts_with("r@") && id.contains("@L7:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing r@L7:dot in {tips:?}"));
    assert!(
        r_l7.contains("L7:C9") && r_l7.contains("L7:C39"),
        "expected both column-labelled last-use lines on r@L7: {r_l7}"
    );
}

#[test]
fn wave3_mut_ref_to_shared_ref_slot_local_and_field() {
    let p45 = render(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1664_stored_reference_slot.rs"),
        true,
        true,
        false,
    );
    let tips45 = all_tooltips(&p45);
    let slot_line = tips45
        .iter()
        .find(|(id, _)| id == "slot@L6-8:line:full_privilege")
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing slot@L6-8:line:full_privilege in {tips45:?}"));
    assert!(
        slot_line.contains("slot mutably borrows a shared reference. You can replace *slot, but direct assignment to **slot is forbidden")
            && slot_line.contains("slot is a mutable reference to r")
            && !slot_line.contains("holds a mutable reference; it can read and write"),
        "expected shared-ref slot wording with referent preserved: {slot_line}"
    );

    let p31 = render(
        include_str!("../../../../rustviz-plugin/tests/mut_ref_to_shared_temp_1131.rs"),
        true,
        true,
        false,
    );
    let tips31 = all_tooltips(&p31);
    let hr_line = tips31
        .iter()
        .find(|(id, _)| id == "h.r@L13-14:line:full_privilege")
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing h.r@L13-14:line:full_privilege in {tips31:?}"));
    assert!(
        hr_line.contains("h.r mutably borrows a shared reference. You can replace *h.r, but direct assignment to **h.r is forbidden")
            && !hr_line.contains("holds a mutable reference; it can read and write"),
        "expected shared-ref slot wording on field h.r: {hr_line}"
    );
}

#[test]
fn wave3_disjoint_const_index_part_borrow() {
    let p20 = render(
        include_str!("../../../../rustviz-plugin/tests/aggregate_hold_end_1941.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&p20);
    let data_dot = tips
        .iter()
        .find(|(id, _)| id.contains("data") && id.contains("@L195:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing data@L195:dot in {tips:?}"));
    assert!(
        data_dot.contains("A mutable borrow of data[0] starts for x. You can't use data as a whole during the borrow")
            && data_dot.contains("A mutable borrow of data[1] starts for y. You can't use data as a whole during the borrow")
            && !data_dot.contains("data's resource is mutably borrowed by x; data can't be used while the borrow is live"),
        "expected disjoint element borrow wording for data[0]/data[1]: {data_dot}"
    );
}

#[test]
fn wave3_shared_downgrade_and_shared_only_container_and_iterators() {
    let p61 = render(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1823_shared_ref_of_mut_siblings.rs"),
        true,
        true,
        false,
    );
    let tips = all_tooltips(&p61);
    let a7 = tips
        .iter()
        .find(|(id, _)| id == "a7@L88:dot:mutable_lend")
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing a7@L88:dot:mutable_lend"));
    assert!(
        a7.contains("v7 receives a shared reference that relies on a mutable borrow of a7")
            && a7.contains("push stores a shared reference in v7, which keeps this mutable borrow live")
            && !a7.contains("push stores the new reference in v7"),
        "a7@L88 should clarify shared downgrade: {a7}"
    );
    let a15 = tips
        .iter()
        .find(|(id, _)| id == "a15@L142:dot:mutable_lend")
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing a15@L142:dot:mutable_lend"));
    assert!(
        a15.contains("id receives a shared reference that relies on a mutable borrow of a15")
            && a15.contains("The shared reference id returns keeps this mutable borrow live; push stores it in v15"),
        "a15@L142 should clarify shared coercion and downgrade: {a15}"
    );
    let h11_arrow = tips
        .iter()
        .find(|(id, _)| id == "h11>a11@L113:arrow:mutable_die")
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing h11>a11@L113:arrow:mutable_die"));
    assert!(
        h11_arrow.contains("If h11 holds a shared reference backed by the mutable borrow of a11"),
        "h11>a11 arrow should not claim h11 holds a mutable borrow: {h11_arrow}"
    );
    let h11_dot = tips
        .iter()
        .find(|(id, _)| id.starts_with("h11@L113:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing h11@L113:dot"));
    assert!(
        h11_dot.contains("The mutable borrow of a11 tracked through h11 ends here")
            && !h11_dot.contains("h11's mutable borrow ends"),
        "h11@L113 dot should not claim h11 holds a mutable borrow: {h11_dot}"
    );

    // Ver20 P52 conditional & opaque iterator item wording
    let p52 = render(
        include_str!("../../../../rustviz-plugin/tests/p4_iterator_review.rs"),
        true,
        true,
        false,
    );
    let tips52 = all_tooltips(&p52);
    assert!(
        tips52.iter().any(|(id, t)| id.contains("a@")
            && id.contains("@L59-61:line:")
            && t.contains("On paths where this borrow was taken, item received it through the `for` loop's iterator")),
        "expected conditional iterator receipt on a@L59-61"
    );
    let opaque_iter = render(
        include_str!("../../../../rustviz-plugin/tests/p4_iterator_storage.rs"),
        true,
        true,
        false,
    );
    let tips_op = all_tooltips(&opaque_iter);
    assert!(
        tips_op.iter().any(|(id, t)| id.contains("wrapped.0@L70-72:line:")
            && t.contains("item's lifetime is tied to this borrow through the `for` loop's iterator")
            && !t.contains("item received this borrow through the `for` loop's iterator")),
        "expected lifetime-tie wording on opaque iterator wrapped.0"
    );
}

#[test]
fn wave4_shared_dots_nested_arms_short_circuit_let_else_and_break_join() {
    // Ver20 P02: nested arm label preserved on borrow end
    let p02 = render(
        include_str!("../../../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_33_arrow_along_leg.rs"),
        true,
        true,
        false,
    );
    let tips02 = all_tooltips(&p02);
    let s4 = tips02
        .iter()
        .find(|(id, _)| id.starts_with("s4@L11:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing s4@L11:dot"));
    assert!(
        s4.contains("On the Else / If / If path: s4's resource is no longer immutably borrowed. This borrow ends when format! returns")
            && !s4.contains("On the If path:"),
        "s4@L11 dropped enclosing Else / If arms: {s4}"
    );

    // Ver19 P15: short-circuit c && preserved on inner if d
    let p15 = render(
        include_str!("../../../../rustviz-plugin/tests/rv3_1921_drop_holder_short_circuit.rs"),
        true,
        true,
        false,
    );
    let tips15 = all_tooltips(&p15);
    let h_l20 = tips15
        .iter()
        .find(|(id, _)| id.contains("h@") && id.contains("@L20:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing h@L20:dot"));
    assert!(
        h_l20.contains("If c is true, on the Else path:")
            && h_l20.contains("If c is true, on the If path:")
            && !h_l20.contains("On the Else and If paths:"),
        "h@L20 omitted outer c && condition: {h_l20}"
    );

    // Ver19 P20 & Ver20 P37: let-else source-side transfers qualified by pattern match
    let p20 = render(
        include_str!("../../../../rustviz-plugin/tests/rv3_issues/1594_letelse_binding_row.rs"),
        true,
        true,
        false,
    );
    let tips20 = all_tooltips(&p20);
    let o_l3 = tips20
        .iter()
        .find(|(id, _)| id.starts_with("o@L3:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing o@L3:dot"));
    assert!(
        o_l3.contains("If the pattern matches: Copy from the Some payload of o to x"),
        "o@L3 missing pattern-match qualifier: {o_l3}"
    );

    let p37 = render(
        include_str!("../../../../rustviz-plugin/tests/holder_tuple_literal_1459.rs"),
        true,
        true,
        false,
    );
    let tips37 = all_tooltips(&p37);
    let r_l34 = tips37
        .iter()
        .find(|(id, _)| id.starts_with("r@L34:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing r@L34:dot"));
    assert!(
        r_l34.contains("If the pattern matches: Copy from field 0 of the Ok payload of r to x2")
            && r_l34.contains("If the pattern matches: Copy from field 1 of the Ok payload of r to y2"),
        "r@L34 missing pattern-match qualifier: {r_l34}"
    );

    // Ver19 P59: scrutinee move feeding alternative arms names each arm
    let p59 = render(
        include_str!("../../../../rustviz-plugin/tests/basic_match2.rs"),
        true,
        true,
        false,
    );
    let tips59 = all_tooltips(&p59);
    let y_l16 = tips59
        .iter()
        .find(|(id, _)| id.starts_with("y@L16:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing y@L16:dot"));
    assert!(
        y_l16.contains("c gets it only on the (Some(s), c) path")
            && y_l16.contains("field 1 of z gets it only on the z path"),
        "y@L16 missing per-arm destination qualifier: {y_l16}"
    );

    // Ver19 P91: inner break-value if join qualified on shared dot with outer join
    let p91 = render(
        include_str!("../../../../rustviz-plugin/tests/vfix14a2_nc5_break_if_value.rs"),
        true,
        true,
        false,
    );
    let tips91 = all_tooltips(&p91);
    let a_l10 = tips91
        .iter()
        .find(|(id, _)| id.starts_with("a@L10:dot:"))
        .map(|(_, t)| t.as_str())
        .unwrap_or_else(|| panic!("missing a@L10:dot"));
    assert!(
        a_l10.contains("On the If path: a may have been moved out, so it can't be used here"),
        "a@L10 inner merge should be qualified On the If path: {a_l10}"
    );
}
