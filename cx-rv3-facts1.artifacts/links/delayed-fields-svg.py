"""Remove a field, the parent, the reference path or the end of this let."""
from svg_replays import run

a = "assign_branch_struct_fields_1483"
b = "branch_holder_lenders_1404"
c = "destructure_cond_struct_1471"
run([
    (a, 10, 12, 0, [("true", "false"), ("*r", "r"), "source", "destination"]),
    (a, 10, 15, 1, [("L50", "L49"), ("1 field", "2 fields"), "role", "hidden"]),
    (a, 10, 15, 2, [("through r", "through s"), ("L50", "L51"), "lane", "column"]),
    (a, 10, 23, 0, [("immutable", "mutable"), "row", "role"]),
    (a, 10, 26, 2, [("h2.0", "h2.1"), "lane", "column"]),
    (b, 9, 258, 0, [("Some", "None"), "row", "source"]),
    (b, 9, 261, 1, [("L35", "L34"), "lane", "column"]),
    (b, 9, 261, 2, [("d.a", "d.b"), ("*x", "*y"), "role", "hidden"]),
    (c, 12, 16, 0, [("requires mut", "allows mut"), "role", "destination"]),
    (c, 12, 16, 1, [("L52", "L53"), "lane", "row"]),
    (c, 12, 23, 2, [("mutable", "immutable"), ("0 arm", "1 arm"), "column", "role"]),
])
