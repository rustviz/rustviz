from svg_replays import run

deferred = "arm_value_after_early_exit_1501"
ref = "arm_ref_handoff_1333"
both = "one_line_arm_overlap_1264"
run([
    (deferred, 3, 24, 1, [("L13", "L12"), ("moved from s", "moved from r"), "column", "hidden", "row"]),
    (deferred, 3, 24, 2, [("moved to t", "moved to u"), "lane"]),
    ("block_break_skips_move_1286", 12, 19, 1, [("L99", "L98"), ("a copy of y", "a copy of z")]),
    ("arm_binding_value_1327", 13, 7, 1, [("immutable reference", "mutable reference"), "row"]),
    (ref, 4, 16, 0, [("Some arm", "None arm"), ("to r2", "to r3"), "role", "hidden"]),
    (ref, 4, 16, 1, [("mutable reference", "immutable reference"), "lane"]),
    ("aggregate_hold_end_1941", 21, 10, 1, [("copy of ra", "copy of rb"), "column"]),
    (both, 3, 8, 0, [("from h", "from f"), "row", "role"]),
    (both, 3, 8, 1, [("moved from h", "moved from f"), "hidden"]),
    ("checked_only_join_1929", 3, 4, 2, [("String isn’t Copy", "String is Copy"),
                                      ("until you assign it a new value", "here", "until reassigned", "here")]),
])
