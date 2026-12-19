from svg_replays import run

run([
    ("shapes/cr_p27_big15", 3, 322, 0,
     [("In either arm", "In the else arm"), ("push_str", "clear"),
      ("the method returns", "push returns", "method return", "return from push"),
      "row", "column", "role", "lane", "hidden"]),
    ("alias_d_other", 5, 0, 0, [("store_second", "store_first"), ("*m", "m")]),
    ("aggregate_hold_end_1941", 26, 24, 0, [("*moved.0", "*moved.1")]),
    ("assign_branch_reborrow_holder_1482", 7, 45, 0, [("until", "after")]),
    ("assign_branch_reborrow_holder_1482", 11, 1, 0, [("as_mut", "as_ref")]),
    ("aggregate_operand_loans_1657", 31, 38, 0, [("requires mut on saved", "requires mut on flag")]),
    ("combos/generic_mem_swap_vs_destr_assign_swap", 6, 14, 0, [("*b", "*a")]),
    ("edition2024/chain_last_use_borrow_end_1279", 5, 12, 0, [("Some arm", "None arm")]),
])
