"""Mutate both redundant word carriers or detach the required arrow alone."""
from svg_replays import run

pair = "known_bugs/1595_struct_arm_parts_moved"
joined = "or_pattern_join_review"
typed = "typed_table_columns"
let = "shared_column_let_new_binding"
new = ("String::new", "String::from")
source = ("String::from", "String::new")
a = ("bp.a", "bp.b")
b = ("bp.b", "bp.a")
run([
    (pair, 45, 0, 0, [new, a], 2400),
    (pair, 45, 3, 0, ["source", "destination", "hidden"]),
    (pair, 45, 4, 0, [new, b, "row"], 2405),
    (pair, 45, 21, 0, [a, "hidden"], 2402),
    (pair, 45, 25, 0, [b, "role"], 2408),
    (joined, 6, 2, 0, ["destination", "lane", "row"]),
    (joined, 6, 1, 1, [("a copy of", "a move from"), "column"]),
    (joined, 6, 6, 1, [("flag", "other"), ("t.0", "t.1"), "hidden"]),
    (joined, 6, 92, 1, [("t.0", "t.1"), "role"]),
    (joined, 6, 3, 0, [source, ("t.1", "t.2")], 195),
    (joined, 6, 4, 0, [("t.2", "t.1"), "row"], 200),
    (joined, 6, 93, 0, [("t.1", "t.2"), "role"], 197),
    (joined, 6, 94, 0, [source, "lane"], 202),
    (let, 8, 1, 0, [source, ("t.0", "t.1")], 164),
    (let, 8, 3, 0, ["hidden", "role", "row"]),
    (let, 9, 3, 0, [("p.name", "p.tag"), source], 191),
    ("shared_column_scope_end", 10, 1, 0, [source, ("p.name", "p.tag")], 179),
    ("shared_column_scope_end", 10, 3, 0, ["destination", "lane"]),
    (typed, 3, 0, 0, [source, ("value.0", "value.1")], 17),
    (typed, 3, 4, 0, [("value.1", "value.0"), "hidden"], 22),
    (typed, 3, 59, 0, [source, "row"], 19),
    (typed, 3, 57, 0, [("value.1", "value.0"), "role"], 25),
])
