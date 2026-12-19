from svg_replays import run

pair = "combos/guard_with_at_binding_copy_range"
array = "combos/guard_with_slice_pattern_array_move"
tmp = "scrutinee_temp_split_1386"
run([
    (pair, 3, 37, 0, [("req.0", "req.1"), "hidden", "lane", "no-lane", "column", "row"]),
    (pair, 3, 40, 0, [("for url", "for code"), "role"]),
    (array, 3, 8, 0, [("arr[0]", "arr[1]"), "row", "lane", "column"]),
    (array, 3, 11, 0, [("for b", "for a"), "hidden"]),
    ("slice_elem_moves_1285", 6, 28, 0, [("arr[0]", "arr[2]")]),
    ("geometry_1907/rv3_1907_2711_28_arrow_along_leg", 3, 40, 0,
     [("both tests", "neither test"), ("String in o", "String in r"), "no-lane"]),
    ("shapes/v13_s10_guard_borrow_binding", 3, 67, 0, [("On each pass", "After the loop"), "column"]),
    ("match_tuple_literal_moves", 3, 111, 0, [("t.1.0", "t.1.1"), "lane"]),
    ("ctor_scrutinee_807", 11, 11, 0, [("Some arm", "None arm"), "lane", "hidden"]),
    ("scrutinee_temp_taken_1367", 13, 24, 0, [("Ok arm", "Err arm"), "column"]),
    ("match_on_borrow_binding_1235", 6, 7, 0, [("assign to s", "assign to t", "assignment to s", "assignment to t")]),
    (tmp, 19, 13, 0, [("matched by a", "matched by n", "reassigning a", "reassigning n"), "role"]),
    (tmp, 19, 16, 0, [("assign to n", "assign to a", "assignment to n", "assignment to a"), "hidden"]),
    ("combos/match_scrutinee_temp_drops_on_early_return", 9, 4, 0,
     [("move s or", "copy s or", "moving or", "copying or"), "row"]),
])
