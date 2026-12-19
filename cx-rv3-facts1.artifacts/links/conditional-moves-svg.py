from svg_replays import run

ctor = "conditional_literal_ctor_part_1267"
early = "staged_residual_drop_1911"
run([
    (ctor, 8, 7, 0, [("has moved.", "was copied.", "d moved.", "d copied."),
                    ("can’t use d", "can use d", "Unusable.", "Usable."), "column", "row", "role"]),
    (ctor, 8, 10, 1, [("If the assignment completes", "When the store fails",
                      "possible assignment", "certain assignment"), ("_t.0", "_t.1"), "lane", "hidden"]),
    (ctor, 8, 11, 2, [("c is true", "c is false"), ("moved from d", "moved from e"), "column"]),
    ("conditional_literal_part_1256", 8, 11, 5, [("else branch", "then branch"), "row", "lane"]),
    ("let_ctor_conditional_1225", 5, 15, 5, [("String in z", "String in q"), "column", "role"]),
    (early, 6, 4, 2, [("? succeeds", "? fails"), ("value.0.0.0", "value.0.0.1"), "column", "row"]),
    (early, 6, 27, 3, [("right", "left"), "lane", "hidden"]),
    ("try_reassign_1151", 13, 2, 2, [("pair.0", "pair.1"), ("? succeeds", "? fails"), "lane"]),
])
