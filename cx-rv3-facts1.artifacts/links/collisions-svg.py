from svg_replays import run

array = "combos/generic_array_slice_pat_copy_vs_move"
single = "struct_literal_moves_1143"
nested = "shapes/v13_s39_big150"
run([
    *[(array, 10, n, 1, [("element 1", "element 2"), ("element 0", "element 1")])
      for n in (3, 4, 5, 6, 7, 8, 9, 14)],
    *[(single, 24, n, 2, [("v5[0].name", "v5[0].other"), "hidden"]) for n in (2, 3, 4, 5, 8)],
    (single, 24, 8, 0, [("field name", "field other"), "row"]),
    (nested, 21, 67, (0, [625]), [("events[0]", "events[2]"), "column"], 625),
    (nested, 21, 69, (0, [625]), [("events[2]", "events[0]"), "role"], 625),
    ("vec_element_evaluation_1682", 3, 2, (0, [26]), [("values[0]", "values[1]"), "row"], 26),
])
