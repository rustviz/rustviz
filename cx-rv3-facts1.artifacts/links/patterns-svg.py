from svg_replays import run

run([
    ("anonymous_copy_source", 3, 2, 1,
     [("assignment to x", "assignment to y", "temporary for x", "temporary for y"),
      "hidden", "row", "lane", "role", "column"]),
    ("anonymous_copy_source", 3, 4, 2, [("moved from c", "moved from q")]),
    ("ctor_scrutinee_807", 14, 24, 3, [("Ok part", "Err part")]),
    ("ctor_let_950", 12, 12, 3, [("first field", "second field")]),
    ("value_not_resource_1163", 14, 3, 3, [("field a", "field b")]),
    ("match_on_temporary_variants", 4, 2, 3, [("Some arm", "None arm")]),
    ("edition2024/dead_else_987", 5, 8, 3, [("first field", "second field"), "hidden"]),
    ("edition2024/dead_else_987", 5, 3, 4, [("moved out", "remains")]),
])
