from svg_replays import run

same = "borrow_struct_overwrite_whole"
guard = "combos/arm_move_followed_by_reinit_conditional_drop_flag"
move = "edition2024/progen_1906_1127_remaining_01"
run([
    ("basic_match", 9, 15, 0, [("Apple arm", "Banana arm"), ("copy of z", "copy of x"), "hidden", "row"]),
    ("combos/fsm_loop_consume_and_reinit_state", 13, 45, 1,
     [("Middle payload", "Start payload"), "lane", "row"]),
    ("combos/at_bind_ref_in_let_else_keeps_whole_and_field_borrowed", 3, 12, 0,
     [("(*opt)", "opt"), ("None arm", "Some arm")]),
    ("combos/cond_init_option_box_moved_in_later_arm", 3, 13, 0, [("Box::new", "Box::other"), "role"]),
    ("box_payload_reassign_893", 7, 256, 0, [("(*bp).a", "(*bp).b"), "column"]),
    ("chain_wording_other_fn_1002", 6, 21, 0, [("whole value", "constant"), ("c is false", "c is true")]),
    ("chain_wording_other_fn_1002", 6, 21, 2, [("p.n", "p.name"), "hidden"]),
    (move, 6, 37, 1, [("value moved from s", "value moved from t"), "column", "lane"]),
    (move, 6, 37, 3, [("tests false then true", "tests true then false")]),
    (same, 16, 40, 1, [("reference to z", "reference to x"), "hidden", "column", "role"]),
    (same, 16, 40, 0, ["hidden", "row"]),
    (same, 16, 40, 3, ["hidden"]),
    (same, 16, 40, 4, [("p.b", "p.a"), "row"]),
    (guard, 8, 14, 0, [("a constant", "a reference"), "hidden"]),
    (guard, 8, 14, 1, [("a Guard", "an Other")]),
])
