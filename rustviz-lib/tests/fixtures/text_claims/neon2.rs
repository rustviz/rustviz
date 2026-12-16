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
        h_l20.starts_with("If c is true: ")
            && !h_l20.contains("On the Else and If paths:")
            && !h_l20.contains("on the Else path")
            && !h_l20.contains("on the If path"),
        "h@L20 should merge complementary Else/If under outer c && condition: {h_l20}"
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
        y_l16.contains("c gets it if the Some(s) arm matches")
            && y_l16.contains("field 1 of z gets it if the z arm matches"),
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

#[test]
fn chunk2_own_c4_lifetime_tracks_empty_option_ref() {
    let p23 = render(
        include_str!("../../../../rustviz-plugin/tests/reference_loan_holders_1862.rs"),
        true,
        true,
        false,
    );
    let left_line = all_tooltips(&p23)
        .into_iter()
        .find(|(id, _)| id == "left@L38-40:line:full_privilege")
        .map(|(_, t)| t)
        .expect("missing left@L38-40:line:full_privilege");
    assert!(
        left_line.contains("It holds no reference here")
            && left_line.contains("The borrow checker tracks the data behind first in left's lifetime")
            && !left_line.contains("keeps the data behind first borrowed"),
        "unexpected left@L38-40 text: {left_line}"
    );

    let loop_exit = render(
        include_str!("../../../../rustviz-plugin/tests/fubatch1_loop_exit_lines.rs"),
        true,
        true,
        false,
    );
    let target_line = all_tooltips(&loop_exit)
        .into_iter()
        .find(|(id, _)| id.starts_with("target@") && id.contains("@L12-14:line:"))
        .map(|(_, t)| t)
        .expect("missing target@L12-14:line");
    assert!(
        target_line.contains("It holds no reference here")
            && target_line.contains("The borrow checker tracks the data behind words in target's lifetime"),
        "unexpected target@L12-14 text: {target_line}"
    );
}

#[test]
fn chunk2_wave6a_order_residual_dedup_outer_continue_and_self_field_reborrow() {
    // V20-P16: residual `?` drop stated once (no verbatim duplicate) + field arrow inherits `?` qualifier
    let p16 = render(
        include_str!("../../../../rustviz-plugin/tests/staged_residual_drop_1911.rs"),
        true,
        true,
        false,
    );
    let tips16 = all_tooltips(&p16);
    let s_l76 = tips16
        .iter()
        .find(|(id, _)| id.starts_with("s@") && id.contains("@L76:dot:"))
        .map(|(_, t)| t.as_str())
        .expect("missing s@L76:dot");
    assert_eq!(
        s_l76.matches("it drops the resource moved from s into the temporary").count(),
        1,
        "duplicate residual drop on s@L76: {s_l76}"
    );
    let plain0_l84 = tips16
        .iter()
        .find(|(id, _)| id.starts_with("plain.0>") && id.contains("@L84:arrow:"))
        .map(|(_, t)| t.as_str())
        .expect("missing plain.0@L84:arrow");
    assert!(
        plain0_l84.contains("On the successful `?` at L84 path: Move from plain.0 to value.0.0.0, as part of plain"),
        "plain.0@L84 arrow missing `?` qualifier: {plain0_l84}"
    );

    // V20-P20: copy@L155 call borrow precedes HoldEnd/LastUseIn; ra@L172 copy arrow carries On the If path
    let p20 = render(
        include_str!("../../../../rustviz-plugin/tests/aggregate_hold_end_1941.rs"),
        true,
        true,
        false,
    );
    let tips20 = all_tooltips(&p20);
    let copy_l155 = tips20
        .iter()
        .find(|(id, _)| id.starts_with("copy@") && id.contains("@L155:dot:"))
        .map(|(_, t)| t.as_str())
        .expect("missing copy@L155:dot");
    assert!(
        copy_l155.find("borrowed by read").unwrap()
            < copy_l155.find("copy's immutable borrow ends").unwrap()
            && copy_l155.find("read no longer borrows").unwrap()
                < copy_l155.find("copy's immutable borrow ends").unwrap(),
        "copy@L155 hold-end preceded read borrow/release: {copy_l155}"
    );
    assert!(
        tips20.iter().any(|(id, t)| {
            id.starts_with("ra") && id.contains(">source") && id.contains("@L172:arrow:")
                && t.contains("On the If path: Copy from ra to source")
        }),
        "ra>source@L172 arrow missing On the If path qualifier"
    );

    // V20-P61: closure parameter arrival precedes call borrow and scope exit
    let p61 = render(
        include_str!("../../../../rustviz-plugin/tests/for_iterator_try_panic.rs"),
        true,
        true,
        false,
    );
    let e_l2 = all_tooltips(&p61)
        .into_iter()
        .find(|(id, _)| id.starts_with("e@") && id.contains("@L2:dot:"))
        .map(|(_, t)| t)
        .expect("missing e@L2:dot");
    assert!(
        e_l2.find("When map_err calls the closure, its parameter e").unwrap()
            < e_l2.find("borrowed by to_string").unwrap(),
        "closure param arrival followed borrow by to_string: {e_l2}"
    );

    // V20-P85: inner `for`-loop iterator temporary names outer loop label on `continue 'outer` / `continue 'scan`
    let p85 = render(
        include_str!("../../../../rustviz-plugin/tests/for_iterator_continue_outer.rs"),
        true,
        true,
        false,
    );
    let tips85 = all_tooltips(&p85);
    assert!(
        tips85.iter().any(|(id, t)| id.contains("@L6:dot:")
            && t.contains("If the outer loop `'outer` goes on through the `continue` at L6 (leaving this loop)")
            && t.contains("for loop over row")),
        "missing outer-loop qualifier on inner iterator temp at L6"
    );
    assert!(
        tips85.iter().any(|(id, t)| id.contains("@L22:dot:")
            && t.contains("If the outer loop `'scan` goes on through the `continue` at L22 (leaving this loop)")
            && t.contains("for loop over it")),
        "missing outer-loop qualifier on inner iterator temp at L22"
    );

    // V20-P52: call mark for `&*self.0` names `*self.0 (through self)` rather than bare `through self`
    let p52 = render(
        include_str!("../../../../rustviz-plugin/tests/p4_iterator_review.rs"),
        true,
        true,
        false,
    );
    let self_l109 = all_tooltips(&p52)
        .into_iter()
        .find(|(id, _)| id.starts_with("self@") && id.contains("@L109:call:"))
        .map(|(_, t)| t)
        .expect("missing self@L109:call");
    assert!(
        self_l109.contains("A shared reference to *self.0 (through self) is passed to std::iter::once"),
        "self@L109:call omitted *self.0: {self_l109}"
    );
}

#[test]
fn chunk2_wave6b_parent_borrow_field_let_chain_calls_and_reborrow_downgrade() {
    // V20-P66: field dot borrowed along with parent carries branch qualifier
    let p66 = render(
        include_str!("../../../../rustviz-plugin/tests/p4_member_call_arms.rs"),
        true,
        true,
        false,
    );
    let p_left = all_tooltips(&p66)
        .into_iter()
        .find(|(id, _)| id.starts_with("p.left@L9:dot:"))
        .map(|(_, t)| t)
        .expect("missing p.left@L9:dot");
    assert!(
        p_left.contains("On the If path: p.left is mutably borrowed along with p by reset"),
        "p.left@L9 missing On the If path: {p_left}"
    );

    // V20-P74 & V20-P91: let-chain call icons carry short-circuit conditions
    let p74 = render(
        include_str!("../../../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_31_arrow_along_leg.rs"),
        true,
        true,
        false,
    );
    let r2_call = all_tooltips(&p74)
        .into_iter()
        .find(|(id, _)| id.starts_with("r2@L10:call:"))
        .map(|(_, t)| t)
        .expect("missing r2@L10:call");
    assert!(
        r2_call.starts_with("If v.first() matches Some(x3):"),
        "r2@L10:call missing let-chain condition: {r2_call}"
    );

    let p91 = render(
        include_str!("../../../../rustviz-plugin/tests/geometry_1907/rv3_1907_2711_15_arrow_along_leg.rs"),
        true,
        true,
        false,
    );
    let tips91 = all_tooltips(&p91);
    assert!(
        tips91.iter().any(|(id, t)| id.starts_with("x@L9:call:") && t.starts_with("If &amp;o matches Some(x):")),
        "x@L9:call missing let-chain condition"
    );
    assert!(
        tips91.iter().any(|(id, t)| id.starts_with("v@L9:call:") && t.starts_with("If &amp;o matches Some(x) and x.len() &gt; 1 is true:")),
        "v@L9:call missing let-chain condition"
    );

    // V19-P61: downgrade reborrow names `*p10` rather than slot `p10`
    let p61 = render(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1823_shared_ref_of_mut_siblings.rs"),
        true,
        true,
        false,
    );
    let tips61 = all_tooltips(&p61);
    assert!(
        tips61.iter().any(|(id, t)| id.starts_with("p10>r10@L107:arrow:")
            && t.contains("Mutable borrow of *p10 (via downgrade)")
            && t.contains("*p10 stays mutably borrowed while r10 is in use")),
        "p10>r10@L107 arrow should name *p10"
    );

    // V19-P72: bare `x's resource is moved` follows incoming Move on same arm
    let p72 = render(
        include_str!("../../../../rustviz-plugin/tests/match_on_temporary_variants.rs"),
        true,
        true,
        false,
    );
    let x_l10 = all_tooltips(&p72)
        .into_iter()
        .find(|(id, _)| id.starts_with("x@L10:dot:"))
        .map(|(_, t)| t)
        .expect("missing x@L10:dot");
    assert!(
        x_l10.find("Move from the value previously taken from a to x").unwrap()
            < x_l10.find("x's resource is moved").unwrap(),
        "outgoing bare move preceded incoming transfer on x@L10: {x_l10}"
    );

    // V20-P90: trunk-dot staged receipt on L23 ra carries On the Else path
    let p90 = render(
        include_str!("../../../../rustviz-plugin/tests/joined_call_histories_1884.rs"),
        true,
        true,
        false,
    );
    let ra_l23 = all_tooltips(&p90)
        .into_iter()
        .find(|(id, _)| id.starts_with("ra@") && id.contains("@L23:dot:"))
        .map(|(_, t)| t)
        .expect("missing ra@L23:dot");
    assert!(
        ra_l23.contains("On the Else path: the value being prepared for ra receives the value returned by promoted"),
        "ra@L23 staged receipt missing On the Else path: {ra_l23}"
    );
}

#[test]
fn chunk2_wave7_reassign_ref_state_and_early_return_order() {
    // V19-P61 L151 r17: `r17 is a shared reference to b17` follows reassignment, not initial `&mut a17`
    let p61 = render(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1823_shared_ref_of_mut_siblings.rs"),
        true,
        true,
        false,
    );
    let r17_l151 = all_tooltips(&p61)
        .into_iter()
        .find(|(id, _)| id.starts_with("r17@L151:dot:"))
        .map(|(_, t)| t)
        .expect("missing r17@L151:dot");
    assert!(
        r17_l151.find("a17").unwrap() < r17_l151.find("r17 is a shared reference to b17").unwrap()
            && r17_l151.find("r17 is assigned a reference").unwrap()
                < r17_l151.find("r17 is a shared reference to b17").unwrap(),
        "b17 referent preceded a17 end / reassignment on r17@L151: {r17_l151}"
    );

    // V19-P82 L15 & L16 v: early-return borrow end precedes early-return drop; let-chain len lend qualified
    let p82 = render(
        include_str!("../../../../rustviz-plugin/tests/edition2024/rv3_1955_13.rs"),
        true,
        true,
        false,
    );
    let tips82 = all_tooltips(&p82);
    let v_l15_early = tips82
        .iter()
        .find(|(id, t)| id.starts_with("v@L15:dot:") && t.contains("early-return `?` at L15"))
        .map(|(_, t)| t.as_str())
        .expect("missing early-return v@L15:dot");
    assert!(
        v_l15_early.find("the mutable borrow of v ends").unwrap()
            < v_l15_early.find("v goes out of scope here").unwrap(),
        "early-return drop preceded borrow end on v@L15: {v_l15_early}"
    );
    assert!(
        tips82.iter().any(|(id, t)| id.starts_with("v@L16:dot:")
            && t.contains("If v.first() matches Some(x): v's resource is immutably borrowed by len")),
        "v@L16 len borrow missing let-chain qualifier"
    );
}

#[test]
fn chunk3_astra_ordering_destructure_box_and_refcell_1line() {
    // 1. destructure_assign_parts #39: departure (a -> tuple) before receipt (b -> a), no bare duplicate.
    let da = render(
        include_str!("../../../../rustviz-plugin/tests/destructure_assign_parts.rs"),
        true,
        true,
        false,
    );
    let a_l18 = all_tooltips(&da)
        .into_iter()
        .find(|(id, _)| id.starts_with("a@L18:dot:"))
        .map(|(_, t)| t)
        .expect("missing a@L18:dot");
    assert!(
        a_l18.find("a's resource is moved to a tuple").unwrap()
            < a_l18.find("Move from the value previously taken from b to a").unwrap(),
        "receipt preceded departure on a@L18: {a_l18}"
    );
    assert!(
        !a_l18.contains("• a's resource is moved.•"),
        "redundant bare move survived on a@L18: {a_l18}"
    );

    // 2. Box drop order (c15_01, c15_10): contents dropped before heap allocation freed.
    for (src, dot_prefix) in [
        (include_str!("../../../../rustviz-plugin/tests/book/c15_01_box_deref.rs"), "y@L6:dot:"),
        (include_str!("../../../../rustviz-plugin/tests/book/c15_10_box_string_move.rs"), "c@L5:dot:"),
    ] {
        let rv = render(src, true, true, false);
        let tip = all_tooltips(&rv)
            .into_iter()
            .find(|(id, _)| id.starts_with(dot_prefix))
            .map(|(_, t)| t)
            .unwrap_or_else(|| panic!("missing {dot_prefix}"));
        assert!(
            tip.find("Its resource is dropped").unwrap()
                < tip.find("The Box's heap allocation is freed here").unwrap(),
            "Box freeing preceded contents drop on {dot_prefix}: {tip}"
        );
    }

    // 3. One-line RefCell probe: inspect(&x); *x.borrow_mut() = 2; — guard write/drop stay after borrow_mut.
    let rc_src = r#"use std::cell::RefCell;
fn inspect(_: &RefCell<i32>) {}
fn main() { let x = RefCell::new(1); inspect(&x); *x.borrow_mut() = 2; }
"#;
    let rc = render(rc_src, true, true, false);
    let x_l3 = all_tooltips(&rc)
        .into_iter()
        .find(|(id, _)| id.starts_with("x@L3:dot:"))
        .map(|(_, t)| t)
        .expect("missing x@L3:dot");
    let p_inspect = x_l3.find("borrowed by inspect").unwrap();
    let p_bm = x_l3.find("borrowed by borrow_mut").unwrap();
    let p_write = x_l3.find("writes through the RefMut guard").unwrap();
    let p_drop = x_l3.find("temporary RefMut guard is dropped here").unwrap();
    let p_bm_end = x_l3.find("borrow borrow_mut took").unwrap();
    assert!(
        p_inspect < p_bm && p_bm < p_write && p_write < p_drop && p_drop < p_bm_end,
        "RefMut guard out of MIR order on x@L3: {x_l3}"
    );
}

#[test]
fn chunk3_astra_content_p48_alias_d_nested_and_partial_index_drop() {
    // 1. P48 #162: arrow describes into_iter consuming ticket and returning the loop iterator.
    let p48 = render(
        include_str!("../../../../rustviz-plugin/tests/p4_iterator_storage.rs"),
        true,
        true,
        false,
    );
    let arrow14 = all_tooltips(&p48)
        .into_iter()
        .find(|(id, _)| id.starts_with("ticket>(temporary)") && id.contains("@L14:arrow:"))
        .map(|(_, t)| t)
        .expect("missing ticket>(temporary)@L14 arrow");
    assert_eq!(
        arrow14,
        "into_iter consumes ticket and returns the loop iterator",
        "unexpected P48 #162 arrow text: {arrow14}"
    );

    // 2. alias_d_nested #103: stopping loans through h.r includes t alongside s and s2.
    let ad = render(
        include_str!("../../../../rustviz-plugin/tests/alias_d_nested.rs"),
        true,
        true,
        false,
    );
    let hr_l17 = all_tooltips(&ad)
        .into_iter()
        .find(|(id, _)| id.starts_with("h.r@L17:dot:"))
        .map(|(_, t)| t)
        .expect("missing h.r@L17:dot");
    assert!(
        hr_l17.contains("stops tracking loans of s, s2 and t through h.r here"),
        "alias_d_nested #103 missing t: {hr_l17}"
    );

    // 3. Partial indexed element field overwrite: a[0].0 = String::new(); drops only a[0].0.
    let arr_src = r#"fn main() {
    let mut a = [(String::new(), String::new())];
    a[0].0 = String::new();
}
"#;
    let arr = render(arr_src, true, true, false);
    let a_l3 = all_tooltips(&arr)
        .into_iter()
        .find(|(id, _)| id.starts_with("a@L3:dot:"))
        .map(|(_, t)| t)
        .expect("missing a@L3:dot");
    assert!(
        a_l3.contains("Only the old a[0].0 drops") && !a_l3.contains("The replaced element of a drops"),
        "a[0].0 overwrite wrongly implied whole-tuple drop: {a_l3}"
    );
}

#[test]
fn chunk3_wording_conciseness_and_path_merge() {
    // 1. Merge complementary Else/If paths under shared `If c is true` prefix.
    let sc = render(
        include_str!("../../../../rustviz-plugin/tests/rv3_1921_drop_holder_short_circuit.rs"),
        true,
        true,
        false,
    );
    let tips_sc = all_tooltips(&sc);
    for prefix in ["h@b10_p1@L20:dot:", "h@b10_p1.0@L20:dot:"] {
        let tip = tips_sc
            .iter()
            .find(|(id, _)| id.starts_with(prefix))
            .map(|(_, t)| t.as_str())
            .unwrap_or_else(|| panic!("missing {prefix}"));
        assert!(
            tip.starts_with("If c is true: ") && !tip.contains("on the Else path") && !tip.contains("on the If path"),
            "duplicate per-path bullets not merged on {prefix}: {tip}"
        );
    }

    // 2. P03 #431 collapsed from 9 bullets to 5 bullets.
    let p03 = render(
        include_str!("../../../../rustviz-plugin/tests/repoint_review.rs"),
        true,
        true,
        false,
    );
    let s_l109 = all_tooltips(&p03)
        .into_iter()
        .find(|(id, _)| id.starts_with("s@b23_p2@L109:dot:"))
        .map(|(_, t)| t)
        .expect("missing s@b23_p2@L109:dot");
    assert!(
        s_l109.matches("• ").count() <= 5
            && s_l109.contains("ends when read returns (r's last use); another loan of s is still live"),
        "P03 #431 not collapsed cleanly: {s_l109}"
    );

    // 3. P32 #73 shortened still-live release phrasing.
    let p32 = render(
        include_str!("../../../../rustviz-plugin/tests/assign_branch_keeps_ref_1430.rs"),
        true,
        true,
        false,
    );
    let b_l17 = all_tooltips(&p32)
        .into_iter()
        .find(|(id, _)| id.starts_with("b@L17:dot:"))
        .map(|(_, t)| t)
        .expect("missing b@L17:dot");
    assert!(
        b_l17.contains("On the If path, any still-live shared borrow of b ends here.")
            && b_l17.contains("On the Else / If path, any still-live shared borrow of b ends here."),
        "P32 #73 not shortened cleanly: {b_l17}"
    );

    // 4. Book c6_05 s@L4 drops redundant reference-transfer boilerplate alongside FormattingBorrow.
    let c605 = render(
        include_str!("../../../../rustviz-plugin/tests/book/c6_05_match_on_ref.rs"),
        true,
        true,
        false,
    );
    let s_l4 = all_tooltips(&c605)
        .into_iter()
        .find(|(id, _)| id.starts_with("s@L4:dot:"))
        .map(|(_, t)| t)
        .expect("missing s@L4:dot");
    assert!(
        !s_l4.contains("The reference itself is transferred; the data it points to is not copied"),
        "redundant formatting boilerplate survived on c6_05 s@L4: {s_l4}"
    );
}

#[test]
fn chunk3_batch3_early_return_order_and_wording_merges() {
    // 1. Early-return scope exit on s@L6 must follow the borrow end of s, not precede it.
    let f1884 = render(
        include_str!("../../../../rustviz-plugin/tests/edition2024/fieldless_sibling_returns_1884.rs"),
        true,
        true,
        false,
    );
    let s_l6 = all_tooltips(&f1884)
        .into_iter()
        .find(|(id, _)| id.starts_with("s@L6:dot:exit_path_drop"))
        .map(|(_, t)| t)
        .expect("missing s@L6:dot:exit_path_drop");
    let end_pos = s_l6
        .find("shared borrow of s ends")
        .unwrap_or_else(|| panic!("missing borrow end on s@L6: {s_l6}"));
    let drop_pos = s_l6
        .find("s goes out of scope here")
        .unwrap_or_else(|| panic!("missing scope exit on s@L6: {s_l6}"));
    assert!(
        end_pos < drop_pos,
        "s@L6 dropped s before ending its borrow: {s_l6}"
    );

    // 2. Book c10_03 self@L12 drops reference-transfer boilerplate on format!.
    let c1003 = render(
        include_str!("../../../../rustviz-plugin/tests/book/c10_03_trait_impl.rs"),
        true,
        true,
        false,
    );
    let self_l12 = all_tooltips(&c1003)
        .into_iter()
        .find(|(id, _)| id.starts_with("self@L12:dot:"))
        .map(|(_, t)| t)
        .expect("missing self@L12:dot");
    assert!(
        !self_l12.contains("The reference itself is transferred; the data it points to is not copied"),
        "format! boilerplate survived on c10_03 self@L12: {self_l12}"
    );

    // 3. Book c15_08 value@L7 joins `NoLongerBorrowed` + `This is the end of the borrow borrow_mut took.`
    // onto one bullet instead of two separate bullets.
    let c1508 = render(
        include_str!("../../../../rustviz-plugin/tests/book/c15_08_rc_refcell.rs"),
        true,
        true,
        false,
    );
    let val_l7 = all_tooltips(&c1508)
        .into_iter()
        .find(|(id, _)| id.starts_with("value@L7:dot:"))
        .map(|(_, t)| t)
        .expect("missing value@L7:dot");
    assert!(
        val_l7.contains("value's resource is no longer immutably borrowed. This is the end of the borrow borrow_mut took."),
        "c15_08 value@L7 did not merge borrow_mut release bullets: {val_l7}"
    );
}
