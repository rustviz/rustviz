//! A projected place through a local reference follows the referent's loan.
//! StorageDead still belongs at its original source location.
use super::review_paths::{at, inspect};
use super::Document;

fn extent(doc: &Document<'_>, field: &str, end: u32, scope: u32) {
    let mut seen = false;
    for s in doc.descendants().filter(|s| {
        s.attribute("data-rv-var") == Some(field)
            && matches!(s.attribute("data-rv-kind"), Some("line" | "branch_line"))
            && !s.attribute("data-rv-state").unwrap().ends_with("gray")
    }) {
        let stop = s
            .attribute("data-rv-line-end")
            .or_else(|| s.attribute("data-rv-line"))
            .unwrap()
            .parse::<u32>()
            .unwrap();
        assert!(stop <= end, "past release {:?}", s.attribute("data-rv-id"));
        seen |= stop == end;
    }
    assert!(seen, "no incoming {field} at L{end}");
    at(doc, &format!("{field}@L{scope}:dot:owner_go_out_of_scope"));
}

#[test]
fn nested_fields_stop_before_exclusive_access_to_the_base() {
    // Inserting &r.a (or &q.v) before edit(&mut s) succeeds. A read
    // after it extends loan 0 across that call, which fails E0499.
    inspect(
        "field_loan",
        include_str!("../../../rustviz-plugin/tests/field_mut_borrow_through_ref.rs"),
        |doc| {
            for name in ["r.a", "r.n", "r.inner", "r.inner.v", "q.v"] {
                extent(doc, name, 42, 57);
            }
            extent(doc, "w2.a", 55, 57);
            at(doc, "r.a@L38-42:line:full_privilege");
            at(doc, "r.n@L37-42:line:full_privilege");
            at(doc, "r.inner@L41-42:line:revoked_privilege");
        },
    );
}

#[test]
fn local_slot_loan_ends_before_the_parameter_is_reassigned() {
    // &held.right after r = next extends the borrow of r, E0506.
    inspect(
        "slot_lifetime",
        include_str!("../../../rustviz-plugin/tests/p4_reference_segments.rs"),
        |doc| {
            extent(doc, "held@b8_p0.right", 14, 17);
            extent(doc, "dst@b15_p0.left", 53, 55);
            // A distinct caller hold ends on L22. There is no local
            // BorrowEnd there and its field still has the parameter's value.
            at(doc, "old@b10_p0.left@L22-23:line:full_privilege");
        },
    );
}

#[test]
fn moving_the_base_is_legal_at_the_end_of_a_pattern_borrow() {
    // Reading r.a before drop(v.a) succeeds and after it fails E0505.
    inspect(
        "arm_loan",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1595_struct_arm_parts_moved.rs"),
        |doc| {
            extent(doc, "r@b24_p1.a", 126, 128);
        },
    );
}

#[test]
fn last_use_inside_the_second_arm_ends_the_field_before_the_join() {
    // &p changes from E0502 to accepted after the write on L13.
    inspect(
        "arm_extent",
        include_str!("../../../rustviz-plugin/tests/edition2024/if_let_chain_field_write.rs"),
        |doc| {
            extent(doc, "r.name", 13, 15);
            at(doc, "r.name@L12-13:branch_line:full_privilege");
        },
    );
}

#[test]
fn branch_writes_preserve_the_live_prefix_until_the_loan_ends() {
    // &fields changes from E0502 to accepted across bb60[6] -> bb61[0].
    inspect(
        "write_extent",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1642_projected_branch_writes.rs"),
        |doc| {
            extent(doc, "field_ref.text", 36, 46);
            at(doc, "field_ref.text@L35-36:line:full_privilege");
        },
    );
}

#[test]
fn a_projected_box_field_stops_at_the_copy() {
    // Moving p gives E0505 before the copy through rr but succeeds after.
    inspect(
        "box_extent",
        include_str!("../../../rustviz-plugin/tests/field_through_box_2025.rs"),
        |doc| {
            extent(doc, "rr.x", 24, 33);
        },
    );
}

#[test]
fn a_sibling_can_have_a_longer_last_segment() {
    inspect(
        "sibling_extent",
        include_str!("../../../rustviz-plugin/tests/whole_struct_borrow_fields_1130_1193.rs"),
        |doc| {
            extent(doc, "r@b16_p0.name", 17, 23);
            extent(doc, "r@b16_p0.age", 17, 23);
            extent(doc, "r@b18_p1.v", 42, 43);
            extent(doc, "r@b18_p1.n", 42, 43);
            at(doc, "r@b18_p1.n@L40-42:line:full_privilege");
        },
    );
}
