from svg_replays import run

alt = "combos/guard_on_or_pattern_runs_per_alt"
packet = "combos/enum_or_pat_drops_unbound_sibling"
frame = "combos/enum_mixed_ref_mut_and_move_fields"
ref = "arm_ref_handoff_1333"
run([
    ("arrow_heads_1316", 9, 5, 0, [("first field", "second field"), ("Copy from", "Move from"), "row"]),
    ("arrow_heads_1316", 9, 7, 1, [("second field", "first field"), "column", "hidden"]),
    ("arrow_heads_1316", 10, 11, 1, [("immutable reference", "mutable reference"), "role"]),
    ("arrow_heads_1316", 10, 13, 0, [("second field", "first field")]),
    (ref, 4, 14, 0, [("Some part", "None part"), ("In the Some arm", "In the None arm"), "lane"]),
    (ref, 4, 14, 2, [("can’t use", "can use"), "row", "hidden"]),
    (frame, 9, 7, 0, [("Packet variant", "Ping variant"), "role"]),
    (frame, 9, 7, 1, [("payload in the Packet", "header in the Packet"), "hidden"]),
    ("combos/expr_nested_match_partial_consume", 11, 14, 2, [("second field", "first field")]),
    (alt, 3, 79, 0, [("pair.1", "pair.0"), "row"]),
    (alt, 3, 95, 1, [("pair.0", "pair.1"), "hidden"]),
    (alt, 3, 79, 2, [("pair.1", "pair.0"), "lane"]),
    (packet, 16, 3, 0, [("Tagged arm", "Small arm"), ("second field", "first field"), "column"]),
    (packet, 16, 5, 1, [("Small part", "Tagged part"), "role", "hidden"]),
])
