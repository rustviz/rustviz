"""Edit the branch transfer and the state visible where both arms meet."""
from svg_replays import run

a = "known_bugs/1666_struct_last_move_in_arms"
b = "known_bugs/1728_struct_nested_maybe_moves"
c = "rv3_issues/1666_struct_last_field_moved_in_every_arm"
d = "rv3_issues/1728_struct_inner_fields_moved_one_per_path"
run([
    (a, 9, 8, 0, [("o.x", "o.y"), "source", "hidden", "row", "destination"]),
    (a, 9, 7, 1, [("At the join", "On return"), "column", "role", "lane"]),
    (a, 9, 17, 0, [("o.p.a", "o.p.b"), "lane", "source"]),
    (a, 9, 19, 1, [("o.p.a", "o.x"), "hidden", "column"]),
    (a, 10, 7, 0, [("is true", "is false"), "row", "role"]),
    (b, 9, 6, 0, [("p.i.a", "p.i.b"), "source", "destination"]),
    (b, 9, 8, 1, [("may have been", "has been", "a possible move", "a definite move"), "lane", "column"]),
    (b, 9, 11, 0, [("else branch", "then branch"), "source", "role"]),
    (b, 9, 10, 1, [("p.i.b", "p.i.a"), "hidden", "lane"]),
    (c, 9, 8, 1, [("At the join", "After the test"), "row", "column"]),
    (c, 9, 17, 0, [("to drop", "to write"), "hidden", "destination"]),
    (d, 9, 6, 0, [("is true", "is false"), "row", "source"]),
    (d, 9, 11, 1, [("p.i.b", "p.i.a"), "column", "hidden"]),
])
