//! Permission is a property of the field at the displayed interval.
//! Last use and non-Copy status do not prevent another assignment.
use super::review_paths::{at, inspect};

fn check(name: &str, source: &str, gaps: &[&str], frozen: &[&str]) {
    inspect(name, source, |doc| {
        for id in gaps.iter().chain(frozen) {
            let key = if gaps.contains(id) {
                "full_privilege"
            } else {
                "partial_privilege"
            };
            let n = at(doc, &format!("{id}:line:{key}"));
            let lines = n
                .children()
                .filter(|x| x.has_tag_name("line"))
                .map(|x| x.attribute("class").unwrap())
                .collect::<Vec<_>>();
            let wanted = if gaps.contains(id) {
                vec!["solid"]
            } else {
                vec!["hollow", "hollow"]
            };
            assert_eq!(lines, wanted, "{id}");
            assert!(n.children().any(|x| x.has_tag_name("polygon")));
        }
    });
}
#[test]
fn last_direct_use_does_not_freeze_a_parameter() {
    check(
        "receiver_end",
        include_str!("../../../rustviz-plugin/tests/book/c5_06_method_mut_self.rs"),
        &["self.n@L7-8", "self.n@L6-7"],
        &[],
    );
}
#[test]
fn method_receivers_at_the_end_of_a_statement() {
    check(
        "receiver_push",
        include_str!("../../../rustviz-plugin/tests/book/m_15_struct_vec_field_method.rs"),
        &["self.items@L6-7", "self.items@L7-8"],
        &[],
    );
}
#[test]
fn assignment_replaces_a_primitive() {
    check(
        "receiver_set",
        include_str!("../../../rustviz-plugin/tests/book/x02_mut_self_field_assign_plain.rs"),
        &["self.n@L6-7", "self.n@L7-8"],
        &[],
    );
}
#[test]
fn a_free_function_can_write_at_both_cuts() {
    check(
        "receiver_free",
        include_str!("../../../rustviz-plugin/tests/book/x03_free_fn_mut_ref_field_compound.rs"),
        &["c@b5_p0.n@L6-7", "c@b5_p0.n@L5-6"],
        &[],
    );
}
#[test]
fn drop_body_before_and_after_formatting() {
    check(
        "receiver_drop",
        include_str!("../../../rustviz-plugin/tests/book/c15_09_drop_early.rs"),
        &["self.data@L6-7", "self.data@L7-8"],
        &[],
    );
}
#[test]
fn temporary_reservation_ends_at_the_call() {
    check(
        "dyn_body",
        include_str!("../../../rustviz-plugin/tests/shapes/v13b_f11_dyn_mut_param.rs"),
        &[
            "self.n@L12-13",
            "self.n@L13-14",
            "self.n@L14-15",
            "self.n@L11-12",
            "self.log@L11-12",
            "self.log@L12-13",
            "self.log@L13-15",
        ],
        &[],
    );
}
#[test]
fn returning_a_sibling_does_not_borrow_the_counter() {
    check(
        "counter_return",
        include_str!("../../../rustviz-plugin/tests/rtfix1_rt13_mut_self_returning_shared_ref.rs"),
        &["self.hits@L8-10", "self.value@L7-8", "self.value@L8-9"],
        &["self.value@L9-10"],
    );
}
#[test]
fn shared_reference_held_in_a_mutable_field_can_be_replaced() {
    check(
        "replace_slot",
        include_str!("../../../rustviz-plugin/tests/borrow_into_element.rs"),
        &["h@b6_p0.r@L11-12"],
        &[],
    );
}

#[test]
fn a_moved_parameter_keeps_its_writable_slot() {
    let src = include_str!("../../../rustviz-plugin/tests/rv3_facts_holds.rs");
    super::brief_conditions::edit(
        src,
        "let moved = h;",
        "let moved = h; let _ = &mut moved.r;",
        None,
    );
    check("moved_slot", src, &["moved.r@L41-42"], &[]);
}

#[test]
fn a_local_still_has_access_while_the_field_is_being_updated() {
    let src = include_str!("../../../rustviz-plugin/tests/ref_write_through_local_mut_ref_1361.rs");
    for body in [
        "let _ = &mut rh.r; rh.r = &t;",
        "rh.r = &t; let _ = &mut rh.r;",
    ] {
        super::brief_conditions::edit(
            src,
            "if c {\n        rh.r = &t;",
            &format!("if c {{\n        {body}"),
            None,
        );
    }
    check(
        "local_slot",
        src,
        &["rh@b15_p4.r@L57-58", "rh@b15_p4.r@L58-59"],
        &[],
    );
}

#[test]
fn a_borrow_on_one_arm_cannot_freeze_the_other() {
    let src = include_str!("../../../rustviz-plugin/tests/p4_reference_segments.rs");
    use super::brief_conditions::edit;
    edit(
        src,
        "held = Some(&*r);",
        "r.left = 0; held = Some(&*r);",
        None,
    );
    edit(
        src,
        "held = Some(&*r);",
        "held = Some(&*r); r.left = 0;",
        Some("E0506"),
    );
    edit(
        src,
        "r.left += 1;\n        held = None;",
        "r.left = 0; r.left += 1; r.left = 0;\n        held = None; r.left = 0;",
        None,
    );
    inspect("arm_slot", src, |doc| {
        for (range, side) in [("155-156", "9.0"), ("157-158", "9.1"), ("158-160", "9.1")] {
            for seq in if range == "157-158" {
                &[""][..]
            } else {
                &["", "#2"][..]
            } {
                let mark = format!("r@b38_p12.left@L{range}:branch_line:full_privilege{seq}");
                let target = at(doc, &mark);
                assert_eq!(target.attribute("data-rv-leg"), Some(side));
                let line = target.next_sibling_element().unwrap();
                assert!(line.has_tag_name("line"), "{mark}");
                assert_eq!(line.attribute("class"), Some("solid"), "{mark}");
                assert_eq!(line.attribute("data-hash"), target.attribute("data-hash"));
                assert!(line
                    .attribute("style")
                    .unwrap()
                    .contains("pointer-events:none"));
                for id in ["/side1", "/side2"] {
                    let outline = at(doc, &format!("{mark}{id}"));
                    assert!(outline
                        .attribute("style")
                        .unwrap()
                        .contains("stroke:transparent"));
                }
            }
        }
        // The borrow survives on the upper arm and at the join.
        for side in ["side1", "side2"] {
            let id = format!("r@b38_p12.left@L156-157:branch_line:partial_privilege/{side}");
            assert!(at(doc, &id)
                .attribute("class")
                .unwrap()
                .starts_with("hollow"));
        }
        assert_eq!(
            at(doc, "r@b38_p12.left@L160-161:line:partial_privilege")
                .children()
                .filter(|v| v.attribute("class") == Some("hollow"))
                .count(),
            2
        );
    });
}
