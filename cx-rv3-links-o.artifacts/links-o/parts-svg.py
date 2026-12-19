"""Attack the selected fields, range, disposition and physical branch."""
from svg_replays import run

slices = "slice_elem_moves_1285"
update = "struct_reassign_from_self_1508"
ordered = "scope_drop_review"
run([
    ("p4_array_moves", 6, 25, 0, [("[1]", "[0]"), ("drops", "moves"), "role", "row", "column", "hidden"]),
    (ordered, 10, 15, 0, [("[1..65]", "[1..64]"), "row", "hidden"]),
    (slices, 7, 13, 0, [("None", "Some"), ("[1]", "[0]"), "lane", "no-lane", "role"]),
    (slices, 7, 71, 0, [("Some", "None"), "row", "column"]),
    (ordered, 29, 11, 0, [("p.z and p.a", "p.a and p.z"), ("true", "false"), "lane", "no-lane", "hidden"]),
    (ordered, 29, 28, 0, [("p.a", "p.moved"), ("false", "true"), "role", "row"]),
    ("known_bugs/1653_or_pattern_unreachable", 8, 115, 0, [
        ("takes the early exit", "succeeds"), ("pending.1", "pending.0"), "column", "lane"]),
    ("reassign_partly_moved", 6, 57, 0, [("w.0", "w.1"), ("fields", "elements"), "role", "hidden"]),
    (update, 12, 117, 0, [("q.a", "q.b"), ("moved out", "kept"), ("true", "false"), "lane", "row"]),
    (update, 12, 34, 0, [("else branch", "then branch"), ("dropped", "kept"), "lane", "column", "hidden"]),
])
