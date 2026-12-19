from svg_replays import run

chain = "edition2024/chain_move_then_reassign_247"
guard = "match_guard_move_then_reassign_247"
run([
    (chain, 4, 5, 0, [("Some arm", "None arm"), ("consume", "copy"), "column", "lane", "no-lane"]),
    (chain, 4, 4, 1, [("s in consume", "z in consume"), "source", "role", "row"]),
    ("intR12_chain_part_conditions", 7, 13, 0, [("a is true", "a is false"), "lane", "no-lane", "hidden"]),
    (guard, 4, 7, 0, [("consume", "clone"), "lane", "no-lane", "row"]),
    (guard, 4, 8, 1, [("Some arm", "None arm"), ("move from", "copy from"), "source", "hidden"]),
    ("rv3_1921_drop_holder_join", 9, 17, 0, [("c is true", "c is false"), "column", "no-lane", "lane"]),
    ("try_block_drops_1656", 5, 45, 0, [("second? succeeds", "second? fails"), "lane", "no-lane", "row"]),
    ("combos/self_consuming_reassign_skips_old_drop", 9, 2, 0, [("this assignment", "another assignment"),
                                                               "column", "role"]),
    ("nfix1_neon_p07_opened_drop", 12, 19, 1, [("self in with_tag", "key in with_tag"), "source", "row"]),
    ("struct_reassign_from_self_1508", 17, 10, 0, [("has moved", "was copied", "z moved", "z copied"),
                                                   ("this assignment", "a later call"), "column", "hidden"]),
])
