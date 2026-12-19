from svg_replays import run

pair = "combos/custom_drop_forbids_destr_assign_struct_unpack"
branch = "combos/let_chain_cond_init_both_branches"
run([
    (pair, 10, 0, 0, [("field a", "field b"), ("field b", "field a"), ("p in drain", "q in drain"),
                      ("String::from", "String::new"), "row", "hidden", "lane", "role", "column"]),
    ("combos/generic_array_slice_pat_copy_vs_move", 10, 7, 1, [("element 1", "element 2")]),
    ("combos/disjoint_tuple_fields_borrow_and_move_separately", 4, 8, 1, [("second field", "first field")]),
    ("combos/nested_match_inside_guard_expr", 4, 1, 0, [("Some value", "Ok value"), "hidden"]),
    # A second sentence independently names the outer Wrap received
    # by unwrap_text. Change both for the outer construction. The move
    # of the inner String still requires the first sentence alone.
    ("combos/enum_nested_match_or_pat_move", 18, 4, 0, [("Wrap", "Next")]),
    ("combos/enum_nested_match_or_pat_move", 18, 2, 0, [("Wrap value", "Next value")]),
    (branch, 4, 2, 0, [("new String", "new Vec"), ("passed to choose", "passed to f"), "row", "lane"]),
    (branch, 4, 7, 0, [("argument 2", "argument 1"), ("None", "Some"), "hidden", "column"]),
    ("combos/let_else_shadows_outer_binding_safely", 4, 0, 0, [("receives None", "receives Some")]),
])
