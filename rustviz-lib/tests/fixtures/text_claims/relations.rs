// Target the folded range too: another correct line on the same
// mark cannot by itself discharge the statement we are checking.
use super::render;

macro_rules! pin {
    ($name:ident, $file:literal, $home:literal, $text:literal, $no:literal, $template:literal) => {
        #[test]
        fn $name() {
            let src = include_str!(concat!("../../../../rustviz-plugin/tests/", $file, ".rs"));
            let panel = render(src, true, false, false);
            let records = panel["facts"]["text_claims"]["records"].as_array().unwrap();
            let mut found = false;
            for r in records.iter().filter(|r| r["target"] == $home) {
                let words = r["text"].as_str().unwrap();
                assert!($no.is_empty() || !words.contains($no), "{}: {words}", $home);
                if words.contains($text)
                    && ($template.is_empty()
                        || r["claims"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|c| c["template"] == $template && c["oracle"] == "pass"))
                {
                    found = true;
                }
            }
            assert!(found, "{} in {} on {}", $text, $file, $home);
        }
    };
}

// Independent ver15 cases, including the two different loans of s2.
pin!(
    cov3b_p01_452,
    "edition2024/rv3_1969_00001",
    "o@L26:dot:static_lend+branch",
    "Rust calls is_some only if the length test passes",
    "Only strings longer than one byte reach is_some",
    ""
);
pin!(
    cov3b_p05_52,
    "ref_to_call_temp_1209",
    "it@L7:dot:mutable_lend+hold_end+mutable_die+mutable_reacquire",
    "The shared borrow of v ends here.",
    "ends with it's last use",
    "borrow.end"
);
pin!(
    cov3b_p06_79,
    "alias_d_replace",
    "h@L15:dot:loan_end",
    "of s2 made at L12: the borrow checker kept it borrowed until h's last use.",
    "made at L12: the borrow checker kept it borrowed until h's last use, because",
    ""
);
pin!(
    cov3b_p10_61,
    "identity_phase",
    "h.w@L11:dot:borrow_end",
    "through h's last use here",
    "",
    ""
);
pin!(
    cov3b_p13_309,
    "edition2024/rv3_1969_00272",
    "s5@L42-43:line:full_privilege",
    "Once computed, the block's value",
    "",
    ""
);
pin!(
    cov3b_p14_60,
    "slice_ref_value",
    "xs@L5:dot:duplicate+static_lend",
    "to check its length",
    "",
    ""
);
pin!(
    cov3b_p15_531,
    "destructure_cond_struct_1471",
    "ka.r@L49:dot:branch",
    "After the branches join, ka.r holds the selected arm's field",
    "",
    ""
);
pin!(
    cov3b_p24_67,
    "get_mut_param_967",
    "v>x@L2:arrow:mutable_borrow",
    "unwrap extracts the reference in Some",
    "",
    ""
);
pin!(
    cov3b_p29_141,
    "edition2024/progen_1906_2711_38_event_on_dead_column",
    "o>m2@L4:arrow:mutable_borrow",
    "unwrap extracts the reference in Some",
    "",
    ""
);
pin!(
    cov3b_p30_0,
    "struct_ref_field_param_moved_1506",
    "closure@L54:closure_frame",
    "On Some, map calls this closure with the payload",
    "map calls this closure once with w",
    ""
);
pin!(
    cov3b_p34_25,
    "known_bugs/1717_two_phase_multiline",
    "v@L14:dot:mutable_lend",
    "prepares a mutable reference to v for remove",
    "",
    ""
);
pin!(
    cov3b_p34_31,
    "known_bugs/1717_two_phase_multiline",
    "r@L11:dot:mutable_lend",
    "prepares a mutable reference through r for push",
    "",
    ""
);
pin!(
    cov3b_p35_17,
    "clos1_map_closure",
    "v@L6:dot:static_lend",
    "prepares a shared reference to v for iter",
    "",
    ""
);
pin!(
    cov3b_b10_18,
    "book/c13_11_sort_by_key_fnmut",
    "list@L4:dot:mutable_lend",
    "prepares a mutable reference to list for sort_by_key",
    "",
    ""
);
pin!(
    cov3b_p42_163,
    "known_bugs/1636_self_struct_update",
    "pair@L20:dot:acquire+branch_join+owner_drop_at_reassign",
    "Each arm moves one field of pair",
    "",
    ""
);
pin!(
    cov3b_p43_183,
    "known_bugs/1736_try_call_arguments",
    "item@L32:dot:acquire",
    "RustViz shows one pass.",
    "may run many times",
    ""
);
pin!(
    cov3b_p43_142,
    "known_bugs/1736_try_call_arguments",
    "s@L8:dot:owner_drop_at_reassign+acquire+exit_path_drop",
    "If the assignment runs, s acquires",
    "",
    ""
);
pin!(
    cov3b_p45_566,
    "if_let_temp_exit_fork_1360",
    "(temporary)@b13_p9@L125:dot:temporary_drop",
    "is dropped here if it was created",
    "a path that never creates it also reaches",
    ""
);
// Aliases, conditional installation, partial moves and permission spans.
pin!(
    cov3b_state_64,
    "exchange_two_mut_refs_1249",
    "c@L22-25:line:partial_privilege",
    "copy_over redirects r3 to d",
    "",
    ""
);
pin!(
    cov3b_state_65,
    "iter_mut_holder_1399",
    "arr@L108-113:line:full_privilege",
    "tracks borrowed data from a2 and t1 through arr",
    "Writing through el sets arr[0] to &t1",
    ""
);
pin!(
    cov3b_state_66,
    "mut_ref_to_ref_write_end_904",
    "a1@L68-71:line:partial_privilege",
    "The write redirects refs[0] to t1",
    "",
    ""
);
pin!(
    cov3b_state_68,
    "ref_copy_into_holder_1384",
    "a1@b3_p0@L10-12:line:partial_privilege",
    "The write redirects refs[0] to t1",
    "",
    ""
);
pin!(
    cov3b_state_70,
    "repoint_review",
    "r@b16_p5@L72-74:line:partial_privilege",
    "r may hold a shared reference",
    "",
    ""
);
pin!(
    cov3b_state_71,
    "rv3_1957_shared_payload_swap",
    "outer@L105-107:branch_line:revoked_privilege/line",
    "On paths where payload still points to outer",
    "The swap replaces &a with &b",
    ""
);
pin!(
    cov3b_state_72,
    "rv3_call_holder_review",
    "right@b45_p1@L95-96:line:partial_privilege",
    "Drop changes left from &alpha to &gamma",
    "reference to alpha",
    ""
);
pin!(
    cov3b_state_74,
    "rv3_issues/1679_iter_mut_store",
    "a@L5-9:line:partial_privilege",
    "If a's resource is shared through refs",
    "set redirects refs[0] to t",
    ""
);
pin!(
    cov3b_state_77,
    "shapes/v13_s39_big150",
    "b@L45:dot:acquire+copy+hold_end+ref_go_out_of_scope",
    "b is a shared reference to an element of the caller's value (initially self.items).",
    "through item",
    ""
);
pin!(
    cov3b_state_81,
    "fub3_reserved_end",
    "v@L23-24:branch_line:full_privilege/line",
    "Returning skips push and ends its reservation of v",
    "",
    ""
);
pin!(
    cov3b_state_88,
    "rv3_issues/1795_two_failing_guards_assign",
    "z@L6:dot:static_lend+static_reacquire",
    "The assignment still takes effect",
    "",
    ""
);
pin!(
    cov3b_state_89,
    "edition2024/fork_edge_places_1884",
    "h@b9_p0@L17-19:line:full_privilege",
    "h still owns h.r",
    "its other fields still can",
    ""
);
pin!(
    cov3b_state_91,
    "geometry_1907/rv3_1907_2711_17_arrow_along_leg",
    "m@L8-9:line:full_privilege",
    "m was a mutable reference",
    "",
    ""
);
pin!(
    cov3b_state_99,
    "scrutinee_temp_split_1386",
    "(temporary)@b22_p9@L110-111:line:full_privilege",
    "owns only the parts",
    "",
    ""
);
pin!(
    cov3b_state_100,
    "scrutinee_temp_split_1386",
    "(temporary)@b24_p11@L132:dot:break_jump",
    "s took the only payload before the break",
    "",
    ""
);
pin!(
    cov3b_state_101,
    "temporary_let_else_update_matched_field",
    "(temporary_2)@L70-71:line:full_privilege",
    "owns only the parts",
    "",
    ""
);
pin!(
    cov3b_state_102,
    "temporary_scrutinee_partly_moved",
    "(temporary_4)@L30-36:branch_line:full_privilege_gray/side1",
    "owns only the parts",
    "",
    ""
);
pin!(
    cov3b_state_105,
    "rv3_issues/1739_repoint_both_nested_arms_mut",
    "p@L7-8:branch_line:full_privilege/line",
    "Both arms reborrow",
    "",
    ""
);
pin!(
    cov3b_state_122,
    "edition2024/normal_fork_ends_1884",
    "r@b5_p0@L8-10:line:partial_privilege",
    "After see, this path no longer uses r",
    "",
    ""
);
pin!(
    cov3b_state_123,
    "edition2024/progen_1906_2711_37_caller_return",
    "r@L11-12:line:partial_privilege",
    "After read, this path no longer uses r",
    "",
    ""
);
pin!(
    cov3b_state_124,
    "fubatch1_loop_exit_lines",
    "target@b3_p0@L10-11:line:full_privilege",
    "Only the Some variant",
    "",
    ""
);
pin!(
    cov3b_state_125,
    "fubatch2_guard_ref_arm_lanes",
    "t@L6-7:line:partial_privilege",
    "If t's resource is shared through r",
    "The guard switches r from t to s",
    ""
);
pin!(
    cov3b_state_128,
    "loop_break_call_arg",
    "rg@L41-42:line:full_privilege",
    "If rg holds a mutable reference to g with exclusive access",
    "take reborrows through rg until it returns",
    ""
);
pin!(
    cov3b_state_129,
    "loop_break_ref_lender",
    "d@L42-43:line:revoked_privilege",
    "r takes over k's borrow",
    "",
    ""
);
pin!(
    cov3b_state_130,
    "match_guard_assigns_ref_after_603",
    "t@L7-8:line:partial_privilege",
    "If t's resource is shared through r",
    "The guard switches r from t to s",
    ""
);
pin!(
    cov3b_state_131,
    "pattern_let_else_struct_ref",
    "y@L8-13:line:full_privilege",
    "The reference in y.part came from",
    "",
    ""
);
pin!(
    cov3b_state_132,
    "reborrow_copy_in_match_arm_1527",
    "m@b9_p3@L72-73:branch_line:partial_privilege/side1",
    "While the data behind m is shared",
    "",
    ""
);
pin!(
    cov3b_state_133,
    "ref_reassigned_other_ref_dead_1439",
    "t8@L108-109:line:partial_privilege",
    "the borrow checker considers loans from different paths",
    "",
    ""
);
pin!(
    cov3b_state_135,
    "reference_loan_holders_1862",
    "left@L37-38:line:full_privilege",
    "Only the Some variant",
    "",
    ""
);
pin!(
    cov3b_state_136,
    "rv3_owner_lines_1852",
    "x@L45-46:line:revoked_privilege",
    "the borrow checker considers loans from different paths",
    "",
    ""
);
pin!(
    cov3b_state_137,
    "vfix2_tree_insert_cursor",
    "slot@L11-12:branch_line:full_privilege_gray/line",
    "This gray segment shows skipped code",
    "",
    ""
);
// Positive results in the independent oracle on installed panels.
pin!(
    cov3b_oracle_0,
    "aggregate_hold_end_1941",
    "selected@L78-79:branch_line:partial_privilege/side1",
    "selected is a shared reference to a",
    "",
    "binding.holds"
);
pin!(
    cov3b_oracle_1,
    "arrow_tracks_1300",
    "r@L25-26:bracket:partial_privilege",
    "r is a shared reference to t",
    "",
    "binding.bracket"
);
pin!(
    cov3b_oracle_2,
    "match_tuple_literal_moves",
    "t.1.0@L13:dot:branch_join",
    "t.1.0 holds a value",
    "",
    "binding.join"
);
pin!(
    cov3b_oracle_3,
    "chained_field_assign_move",
    "p@L16:dot:owner_go_out_of_scope",
    "p goes out of scope",
    "",
    "binding.drop"
);
pin!(
    cov3b_oracle_4,
    "branch_mut_lend_move_1132",
    "w@L36:dot:owner_drop_at_reassign+acquire",
    "runtime drop flag",
    "",
    "binding.install"
);
pin!(
    cov3b_oracle_5,
    "approx_method_chain_687",
    "w@L10:dot:acquire",
    "returned by collect",
    "",
    "binding.install"
);
pin!(
    cov3b_oracle_6,
    "advanced_deref",
    "x>y@L4:arrow:static_borrow",
    "Immutable borrow from x to y",
    "",
    "borrow.issue"
);
pin!(
    cov3b_oracle_7,
    "cursor_loop_match_2023",
    "cur@L8:dot:last_use+mutable_lend+hold_end+mutable_reacquire+branch",
    "This is the end of the borrow as_mut took",
    "",
    "borrow.end"
);

// The tuple builder reads _12.1 here. The first call reads _12.0 (owned).
#[test]
fn cov3b_second_format_argument() {
    let src = include_str!("../../../../rustviz-plugin/tests/y2_owner_value.rs");
    let panel = render(src, true, false, false);
    let rows = panel["facts"]["text_claims"]["records"].as_array().unwrap();
    assert!(rows.iter().any(|r| {
        r["target"] == "other@b3_p0@L8:call:pass_by_static_reference"
            && r["claims"].as_array().unwrap().iter().any(|c| {
                c["template"] == "flow.passed"
                    && c["oracle"] == "pass"
                    && c["marks"][0] == "Operand(bb7[4])"
            })
    }));
}

// Track every static candidate even if only one input would win at run time.
pin!(
    cov3d_concrete_1475,
    "cond_holder_local_ref_1475",
    "s2@b3_p0@L17-18:branch_line:revoked_privilege#2/line",
    "tracks borrowed data from s1 and s2 through x",
    "x mutably borrows s2",
    ""
);
pin!(
    cov3d_concrete_1470,
    "ctor_cond_assign_holder_1470",
    "a@b5_p2@L36-37:line:partial_privilege",
    "tracks borrowed data from a and b through m",
    "m holds Some(&b)",
    ""
);
pin!(
    cov3d_concrete_1405,
    "branch_destructure_lenders_1405",
    "w2@L30-32:branch_line:partial_privilege_gray#2/side1",
    "On some paths, w2 stays borrowed while y is in use",
    "y points to w1",
    ""
);
pin!(
    cov3d_concrete_1453,
    "branch_local_ref_value_1453",
    "s1@L42-43:line:partial_privilege",
    "tracks borrowed data from s1 and s2 through h",
    "h holds Some(&s2)",
    ""
);
pin!(
    cov3d_concrete_659,
    "field_write_in_arm_end_659",
    "t@L18-19:line:partial_privilege",
    "tracks borrowed data from s and t through o",
    "o.inner.r points to t",
    ""
);
pin!(
    cov3d_concrete_1069,
    "let_ref_arms_1069",
    "t@L10-11:line:partial_privilege",
    "tracks borrowed data from s and t through r",
    "r points to t",
    ""
);
pin!(
    cov3d_concrete_1482,
    "assign_branch_reborrow_holder_1482",
    "y@b6_p1@L72-73:line:full_privilege",
    "keeps z borrowed while y is in use",
    "y holds Some(&mut z). push changes z, leaving the reference in place",
    ""
);
pin!(
    cov3d_concrete_1513,
    "reborrow_last_used_in_one_arm_1513",
    "r2@b6_p2@L34-35:line:partial_privilege",
    "If r2 is a shared reference to s",
    "s is nonempty, so Rust skips the read",
    ""
);
pin!(
    cov3d_concrete_1523,
    "closure_capture_arm_tail_1523",
    "s7@L40:dot:mutable_reacquire",
    "This borrow ends when c4 returns (last use of c4)",
    "even if",
    ""
);
