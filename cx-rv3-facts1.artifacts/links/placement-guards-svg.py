from svg_replays import run

entry = "edition2024/progen_1906_1127_06_borrow_kind_mismatch"
run([
    (entry, 3, 22, 0, ["no-lane", ("Some arm", "None arm"), ("mutable borrow", "immutable borrow")]),
    ("geometry_1907/rv3_1907_1127_04_arrow_along_leg", 3, 13, 0,
     ["no-lane", ("Some arm", "None arm"), ("immutable borrow", "mutable borrow")]),
    ("rv3_issues/1592_match_arm_binding_repoint", 3, 25, 0,
     ["no-lane", ("Some arm", "None arm"), ("immutable borrow", "mutable borrow")]),
    ("folded_join_1966", 3, 0, 0, [("parameter 1", "parameter 2", "Parameter 1", "Parameter 2"), "hidden"]),
])
