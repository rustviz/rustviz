//! Read the displayed event independently of the presence or verdict
//! of a claim. Check the qualifier on the same mark as the sentence.
use super::{Value, render};

fn check(panel: &Value, id: &str, words: &str, forbidden: &str) {
    let doc = roxmltree::Document::parse(panel["timeline_panel"].as_str().unwrap()).unwrap();
    let html = doc.descendants()
        .find(|node| node.attribute("data-rv-id") == Some(id))
        .and_then(|node| node.attribute("data-tooltip-text"))
        .unwrap_or_else(|| panic!("missing {id}"));
    let mut tag = false;
    let visible: String = html.chars().filter(|&c| {
        if c == '<' { tag = true; }
        let shown = !tag;
        if c == '>' { tag = false; }
        shown
    }).collect();
    assert!(visible.contains(words), "{id}: missing {words:?} in {visible}");
    if id.ends_with(":owner_go_out_of_scope+init_ref_param") {
        assert!(visible.find(words).unwrap() < visible.find("goes out of scope").unwrap(), "{visible}");
    }
    if id.ends_with(":pass_by_mutable_reference+pass_by_static_reference") {
        assert!(visible.find("is_empty").unwrap() < visible.find("first_mut").unwrap(), "{visible}");
    }
    assert!(forbidden.is_empty() || !visible.contains(forbidden), "{id}: {visible}");
}

macro_rules! pin {
    ($name:ident, $src:literal, $(($id:literal, $yes:literal, $no:literal)),+ $(,)?) => {
        #[test]
        fn $name() {
            let panel = render(include_str!(concat!("../../../../rustviz-plugin/tests/", $src, ".rs")), true, true, false);
            $(check(&panel, $id, $yes, $no);)+
        }
    };
}

pin!(
    joined_reborrow,
    "p4_reference_segments",
    ("slot@b17_p0@L68:dot:mutable_borrow+acquire+mutable_reacquire", "If kept borrowed through slot", "still refers"),
    ("kept@b17_p0@L68:dot:mutable_die", "Reassigning slot leaves kept's reference unchanged", "still refers"),
    ("next@b17_p4@L70:dot:write_through_ref", "kept.left", "next.left"),
    ("spare@L70:dot:mutable_reacquire+hold_end+write_through_ref", "kept.left", "next.left"),
    ("spare@L70:dot:mutable_reacquire+hold_end+write_through_ref", "If kept borrowed through spare, that loan ends here", "kept no longer borrows"),
);

pin!(
    reservations_follow_the_field,
    "p4_reference_segments",
    ("r@b28_p7@L92:dot:static_reacquire+static_lend", "r.items stays reserved", "r stays reserved"),
);

pin!(
    element_from_two_fields,
    "two_field_borrow_through_ref_1080",
    ("x@L60:dot:duplicate+acquire+mutable_die+hold_end+write_through_ref", "loans from self.items and self.other through x", "borrow of self.items or self.other"),
    ("x@L60:dot:duplicate+acquire+mutable_die+hold_end+write_through_ref", "the value at *x is modified through x", "through x (at *x)"),
);

pin!(
    fields_of_the_yielded_element,
    "for_tuple_pattern_borrow",
    ("n@b3_p1@L9:dot:static_lend+mutable_die+static_reacquire", "field 0 of the yielded element of m", "borrow of m ends"),
    ("s@b3_p1@L8:dot:mutable_lend+mutable_die+mutable_reacquire", "field 1 of the yielded element of m", "borrow of m ends"),
);

pin!(
    store_and_lifetime_tie,
    "alias_d_slot_raw",
    ("q>m@L13:arrow:static_borrow", "stores the shared reference in second", "to m (via"),
    ("q@L13:dot:last_use+static_lend", "stores a shared reference to q in second", "in *m"),
    ("second@b5_p1@L13:dot:last_use+mutable_lend+static_borrow+mutable_reacquire", "If the later macro", "Inside this macro"),
);

pin!(
    shared_slot,
    "known_bugs/1131_mut_ref_to_temp_ref",
    ("r@L5-6:line:full_privilege", "direct assignment to **r is forbidden", "write the borrowed value"),
);

pin!(
    whole_value_restriction,
    "rv3_part_loan_arms",
    ("p@b17_p5@L53-54:branch_line:revoked_privilege#2", "can't use p as a whole", "p can't be used"),
);

pin!(
    try_and_arms,
    "p4_join_review",
    ("a@b15_p2@L97:dot:duplicate+exit_path_scope_end", "On the If path: the value previously taken from a", "On the Else path"),
    ("b@b15_p2@L97:dot:duplicate+exit_path_scope_end", "On the Else path: the value previously taken from b", "On the If path"),
    ("c@b16_p12@L103:dot:duplicate+exit_path_scope_end", "On the successful", ""),
);

pin!(
    fn_once_bound,
    "approx_closure_body_133",
    ("closure@L14:closure_frame", "FnOnce bound allows", "at most once"),
    ("f@L11:dot:static_lend+closure_body_borrow", "borrows f through its capture", "f immutably borrows f"),
);

pin!(
    static_loan_after_store,
    "store_through_mut_ref_1124",
    ("r1>a@b7_p0@L9:arrow:static_die", "tracked this loan through r1", "could refer to"),
);

pin!(
    entry_before_exit,
    "edition2024/progen_1906_2711_44_oracle_usable",
    ("_s@L6:dot:owner_go_out_of_scope+init_ref_param", "_s acquires ownership from the caller", ""),
);

pin!(
    timing_of_write,
    "advanced_deref3",
    ("x@L5-6:line:partial_privilege", "later write through b", "The write redirects"),
);

pin!(
    possible_alias_input,
    "alias_d_capture",
    ("h.r@L15-16:line:partial_privilege", "another target after an indirect write", ""),
    ("h.r@L16:dot:static_lend+static_die+static_reacquire", "changed the source of h.r", "which reference h.r holds"),
);

pin!(
    shared_tuple_field,
    "known_bugs/1662_arm_loan_kinds",
    ("w>a@L23:arrow:mutable_die", "shared reference backed by the mutable borrow of a", "w holds a mutable borrow"),
    ("w@L22:dot:mutable_lend+static_borrow+mutable_reacquire", "If the argument borrows a", "this operand"),
    ("w@L22:dot:mutable_lend+static_borrow+mutable_reacquire", "If the argument borrows b", "this operand"),
);

pin!(
    coerced_arms,
    "known_bugs/1662_arm_loan_kinds",
    ("source>joined@L40:arrow:mutable_borrow", "On the If path", "On the Else path"),
    ("source>joined@L40:arrow:static_borrow", "On the Else path", "On the If path"),
    ("x@b10_p1>r@b10_p2@L61:arrow:mutable_borrow", "On the If path", "On the Else path"),
    ("x@b10_p1>r@b10_p2@L61:arrow:static_borrow", "On the Else path", "On the If path"),
);

pin!(
    shared_test_first,
    "two_field_borrow_through_ref_1080",
    ("a@b9_p1@L22:call:pass_by_mutable_reference+pass_by_static_reference", "On the Else path: A mutable reference through a is passed to first_mut", "On the If path"),
);

pin!(
    boxed_projection,
    "box_list_while_let_2018",
    ("n.val@L8:dot:acquire", "Field val of the boxed value", ""),
    ("n.next@L8:dot:acquire", "Field next of the boxed value", ""),
);

pin!(
    nested_let_chain,
    "geometry_1907/rv3_1907_1127_10_arrow_along_leg",
    ("o@L6:dot:static_lend+static_reacquire", "If that let-chain fails", "If the condition fails"),
);

pin!(
    scope_of_inner_join,
    "geometry_1907/rv3_1907_2711_25_arrow_along_leg",
    ("tp@L30:dot:branch_join#2", "path reaching this inner join", ""),
    ("tp.0@L30:dot:branch_join#2", "path reaching this inner join", ""),
);

pin!(
    lifetime_through_holder,
    "known_bugs/1677_drop_holder_rhs",
    ("p.h.0@L89:dot:ref_go_out_of_scope+static_die", "tracks the shared borrow of old through p.h.0", "p.h.0's shared borrow"),
);

pin!(
    return_arm_scope,
    "return_if_in_branch",
    ("p@L6:dot:exit_path_move+exit_path_scope_end+exit_path_drop+branch_join", "Within this return expression", ""),
    ("q@L6:dot:exit_path_move+exit_path_drop+exit_path_scope_end+branch_join", "Within this return expression", ""),
);

pin!(
    tuple_argument_paths,
    "known_bugs/1662_arm_loan_kinds",
    ("r@b5_p1>push@L22:arrow:copy", "On the If path: Copy from r to field 0", "On the Else path"),
    ("b@L22:call:pass_by_static_reference", "On the Else path: A shared reference to b", "On the If path"),
);

pin!(
    repeat_consumes_without_promising_storage,
    "vec_macro_moves",
    ("w@L17:dot:move", "Move from w to vec!", "moved to h"),
);

pin!(
    unused_borrow_is_not_a_store,
    "rv3_part_loan_arms",
    ("h@L26-28:line:full_privilege", "initially *h.shared", "indirect write"),
);

pin!(
    partial_or_whole_exhausts_drop,
    "issue_1909_review_drop",
    ("p@b4_p0@L7:dot:owner_go_out_of_scope", "any parts needing drop were moved out earlier", "its value was moved out"),
);

pin!(
    constant_is_an_operand,
    "book/c5_01_struct_field_read",
    ("user1.active@L10:dot:field_prepared", "initializer for field active of user1 uses the constant true", "user1 is true"),
);

pin!(
    while_exit_next_to_inner_join,
    "vfix8_while_true_back_edge",
    ("s@b6_p2@L46:dot:static_reacquire+branch_join", "On the path that leaves the loop: s's resource is no longer immutably borrowed", ""),
);

pin!(
    repeated_argument_drop_flag,
    "edition2024/rv3_1969_00277",
    ("p@L19:dot:exit_path_drop", "is dropped here if it is initialized", "never runs"),
);

pin!(
    repeated_guard_move,
    "edition2024/rv3_1969_00283",
    ("s4@L59-62:line:full_privilege_uninit", "s4 may have been moved out", "is the owner"),
);

pin!(
    repeated_guard_restoration,
    "loop_maybe_init_nested_assign_1514",
    ("s@L11-12:branch_line:full_privilege_uninit", "s may have been moved out", "is the owner"),
);

pin!(
    opposite_guard_move,
    "mixed_init_review_1902",
    ("s@b3_p0@L7-8:branch_line:full_privilege_uninit", "s may have been moved out", "is the owner"),
);

pin!(
    repeated_else_if_move,
    "nested_arm_local_borrowed_1522",
    ("s4@b11_p0@L69-70:line:full_privilege_uninit", "s4 may have been moved out", "is the owner"),
);

pin!(
    repeated_guard_return,
    "rv3_issues/1569_nested_return_other_arm",
    ("s@L9-10:line:full_privilege_uninit", "s may have been moved out", "is the owner"),
);
