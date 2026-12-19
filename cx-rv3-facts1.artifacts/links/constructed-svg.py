from svg_replays import run

run([
    ("arrow_heads_1316", 14, 101, 0, [("first receives", "second receives"), "row", "hidden"]),
    ("box_zst_drop_1608", 7, 1, 0, [("Token", "Other"), ("Box::new", "Box::leak"), "role", "lane"]),
    ("combos/btree_prune_one_child_drop_flag", 17, 1, 0, [("Leaf(…)", "Leaf"), "column"]),
    ("combos/enum_let_chain_partial_consumption", 10, 7, 0, [("argument 2", "argument 1"), "hidden"]),
    ("bkfix3_review", 23, 23, 0, [(" as argument 2", ""), ("None", "Err(…)")]),
    ("p4_iterator_review", 32, 60, 0, [("Err(…)", "Ok(…)"), "column"]),
    ("rv3_write_targets", 11, 31, 0, [("Fields { … }", "Fields(…)"), "lane"]),
    ("call_arg_branch_value_1174", 6, 56, 0, [("take_opt receives", "When c is true, take_opt receives")]),
    ("combos/bst_rotate_reinit_moved_child", 14, 3, 0, [("Branch { … }", "Node { … }"), "row"]),
    ("combos/try_op_in_destr_assign_rhs_preserves_old_lhs_on_none", 9, 3, 0, [("argument 3", "argument 2")]),
    ("try_two_operands_on_a_line", 4, 0, 0, [(" as argument 2", ""), ("Ok(…).", "Err(…)."), "hidden"]),
    ("tuple_scrutinee_drops", 10, 118, 0, [("None.", "Some(…)."), (" as argument 2", ""), "lane"]),
    ("combos/destr_assign_array_pattern_swaps_and_drops_old", 10, 0, 0, [("argument 2", "argument 3"), "role"]),
])
