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
