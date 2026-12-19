from svg_replays import run

pair = "combos/arm_move_then_destr_assign_restores_both"
run([
    (pair, 4, 0, 0, [("a in cycle", "b in cycle"), ("String::from", "String::new"),
                     "role", "hidden", "row", "column", "lane"]),
    (pair, 4, 1, 0, [("b in cycle", "a in cycle")]),
    ("box_rebox_branch_1220", 3, 9, 0, [("When c is true", "When c is false"), ("Box::new", "Box::leak"),
                                       "column", "hidden", "lane"]),
    ("box_rebox_branch_1220", 5, 8, 0, [("In the 1 arm", "In the 0 arm")]),
    ("arrow_heads_1316", 14, 0, 0, [("s in wrap", "t in wrap"), "hidden"]),
    ("cn1_census_producers", 14, 6, 0, [("v in else_end", "v in f"), ("vec!", "format!"), "column", "role"]),
    ("arrow_tracks_1300", 20, 4, 0, [("vec!", "Vec::new"), "hidden"]),
    ("fub3_break_return", 5, 9, 0, [("into_iter", "iter"), "row"]),
    ("borrow_through_chain_1266", 3, 17, 0, [("last_mut", "first_mut"), "column"]),
    ("borrow_through_chain_1266", 3, 122, 0, [("goes to", "moves to"), ("max", "min"), "hidden", "row"]),
])
