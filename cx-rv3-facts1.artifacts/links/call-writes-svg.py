from svg_replays import run

field = "borrow_struct_field_overwrite_call"
arm = "known_bugs/1796_dead_loan_maybe_repoint"
chain = "intR12_chain_part_conditions"
run([
    (field, 26, 31, 0, [("o.inner", "o.inner.r"), ("mk", "make"), "hidden", "destination"]),
    (field, 27, 22, 1, [("p.inner", "q.inner"), "column", "role"]),
    (field, 28, 25, 0, [("view", "other"), "row", "source"]),
    ("borrow_struct_overwrite_call", 18, 24, 1, [("moved", "received"), "lane"]),
    ("borrow_through_aggregate_1340", 51, 94, 1, [("received", "moved"), "hidden", "column"]),
    ("combos/enum_cond_then_let_chain_drop_flag", 9, 16, 0, [("matching Owned", "matching Ref"), "destination"]),
    ("combos/option_box_let_else_pop_and_reinit", 9, 27, 0, [("st.count", "st.old"), "row"]),
    ("downgrade_through_call_1510", 12, 18, 1, [("immutable reference", "mutable reference"), "hidden"]),
    ("field_write_in_arm_end_659", 11, 183, 1, [("When c is true", "When c is false"), "column", "no-lane"]),
    ("mutAssignOp", 5, 10, 0, [("replacement", "borrow"), "hidden", "lane"]),
    ("loop_break_destructure_init_1396", 13, 62, 1, [("requires mut on x", "requires mut on y"), "hidden"]),
    (arm, 4, 25, 0, [("When c is true", "When c is false"), "lane"]),
    (arm, 4, 25, 1, [("When c is true, ", ""), ("old value", "new value"), "no-lane"]),
    (chain, 4, 12, 0, [(" and stop is true", ""), "row"]),
    (chain, 5, 12, 1, [("go is false", "go is true"), "role"]),
])
