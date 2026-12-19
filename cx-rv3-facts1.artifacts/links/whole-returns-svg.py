from svg_replays import run

combo = "combos/"
tree = combo + "generic_tree_eval_unwind_drop_diff"
loop = combo + "return_value_moves_generic_t_vs_copies_t_copy"
closure = combo + "closure_return_val_drops_closure_locals_only"
run([
    ("closure_kept_by_callee", 3, 2, 0, [("return value", "second argument"), "source", "destination", "row"]),
    ("closure_arg_ref_captures", 7, 1, 1, [("moved", "copied"), "role", "hidden"]),
    ("known_bugs/1128_mut_ref_through_generic", 3, 2, 0, [("from x", "from y"), "lane"]),
    (combo + "cond_init_generic_param_used_twice_only_if_copy", 5, 26, 1,
     [("can’t use", "can use", "Unusable", "Usable"), "column", "row"]),
    (combo + "generic_array_slice_pat_copy_vs_move", 7, 4, 0, [("from first", "from last"), "hidden"]),
    (tree, 12, 7, 1, [("One arm", "Two arm"), ("moved.", "copied."), "column"]),
    (tree, 12, 19, 0, [("boom is false", "boom is true"), "source"]),
    (loop, 3, 27, 0, [("loop runs out of items", "loop exits early"), "role", "hidden"]),
    (loop, 3, 29, 1, [("items is true", "items is false"), "lane"]),
    (closure, 4, 22, 1, [("is true", "is false"), "row", "lane", "no-lane", "column"]),
    (closure, 4, 38, 0, [("is false", "is true"), "source"]),
    ("vfix1_closure_break_in_loop", 4, 79, 1, [("After the loop", "On each pass"), "hidden"]),
    ("shapes/v13_s45_closure_returns_local", 4, 14, 1, [("until", "after"), "role", "column"]),
    ("vfix1_closure_early_return", 4, 7, 1, [("long is false", "long is true"), "no-lane"]),
])
