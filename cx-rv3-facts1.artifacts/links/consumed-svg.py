from svg_replays import run

closure = "edition2024/progen_1906_restored_closure"
box = "box_holds_mut_ref_1282"
arm = "exit_after_nested_reinit_1135"
two = "param_ref_value_column"
run([
    ("borrow_wording_review_1909", 38, 1, 0, [("FnOnce call", "closure call"), "hidden", "role"]),
    ("combos/generic_fn_once_vs_fn_mut_closure_dispatch", 5, 5, 1, [("moved", "remains"), "row"]),
    (closure, 3, 26, 0, [("consume is true", "consume is false"), ("closure call", "FnOnce call"), "lane"]),
    (closure, 3, 26, 1, [("moved", "remains"), "column", "hidden"]),
    ("call_reborrow_kinds", 8, 39, 0, [("to t in take", "to r in take"),
                                      ("mutable reference", "immutable reference", "from y", "from z"), "row"]),
    (box, 14, 10, 0, [("r7 to Box::new", "r8 to Box::new"), "role"]),
    (box, 14, 10, 1, [("last direct use", "first direct use"), ("go is true", "go is false"), "hidden"]),
    (box, 6, 2, 1, [("into Box::new", "into Rc::new"), "column"]),
    ("boxed_closure_borrow_1104", 3, 4, 0, [("to Box::new", "to Rc::new"), "hidden"]),
    ("chain_writes_1082", 5, 19, 0, [("to chain", "to zip"), "lane"]),
    (arm, 6, 17, 0, [("c1 is true", "c1 is false"), "row"]),
    (arm, 6, 17, 1, [("c1 is true", "c1 is false"), "lane"]),
    (two, 5, 8, 0, [("argument 1", "argument 2"), "role"]),
    (two, 5, 14, 0, [("argument 2", "argument 1"), "hidden"]),
    ("combos/closure_in_loop_uses_mem_replace_to_stay_fnmut", 5, 12, 0, [("argument 2", "argument 1")]),
])
