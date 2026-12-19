from svg_replays import run

mixed = "known_bugs/1682_mixed_vec_elements"
run([
    (mixed, 5, 12, 1, [("element 1", "element 0"), ("moved from item", "copied from item"), "column", "hidden"]),
    (mixed, 7, 8, 0, [("flag is true", "flag is false"), ("has moved.", "stays.", "yes moved.", "yes stays."),
                     "row", "no-lane"]),
    (mixed, 7, 34, 1, [("else branch", "then branch"), "column", "role", "no-lane"]),
    ("vec_macro_moves", 5, 21, 1, [("repeated value", "repeat count"), "hidden", "row", "lane"]),
    ("shapes/v13_s39_big150", 21, 69, 1, [("Added", "Deleted"), ("element 2", "element 0"), "column"]),
    ("struct_literal_moves_1143", 31, 4, 1, [("field name", "field bio"), "lane", "role"]),
    ("vec_element_evaluation_1682", 3, 2, 0,
     [("can’t use item", "can use item", "Unusable until", "Usable until"), "column", "row"]),
    ("move_evaluation_review", 11, 3, 1, [("repeated value", "repeat count"), "row", "column"]),
    ("staged_residual_drop_1911", 22, 3, 1, [("element 0", "element 1"), "role", "hidden"]),
])
