"""Require the use, disposal and final edge on both hovers."""
from svg_replays import run

a = "assign_unmodelled_place"
b = "index_assign_through_ref"
c = "copy_write_contract_1966"
d = "element_write_in_arm"
e = "known_bugs/1642_projected_branch_writes"
f = "struct_literal_moves_1143"
run([
    (a, 8, 47, 1, [("v[0]", "v[1]"), "role", "column"]),
    (a, 8, 51, 0, [("old element", "new element"), "row"]),
    (a, 8, 52, 0, [("before", "after"), "hidden"]),
    (b, 4, 8, 0, [("*dst", "dst"), ("last direct", "first direct", "Last direct", "First direct"), "column"]),
    (b, 4, 13, 1, [("dst[0]", "dst[1]"), "role"]),
    (c, 6, 64, 0, [("last direct", "first direct", "Last direct", "First direct"), ("ends", "starts"), "row"]),
    (c, 6, 59, 1, [("xs[0]", "xs[1]"), "hidden"]),
    (d, 3, 135, 0, [("c is true", "c is false"), ("before", "after"), "no-lane"]),
    (d, 3, 139, 1, [("u[0]", "u[1]"), "lane"]),
    (d, 3, 157, 0, [("else branch", "first branch"), "no-lane"]),
    (d, 3, 152, 1, [("u[1]", "u[0]"), "role"]),
    (e, 5, 105, 0, [("Some arm", "None arm"), "no-lane"]),
    (e, 5, 110, 1, [("values[0]", "values[1]"), "hidden"]),
    (e, 5, 130, 0, [("matches None", "matches Some"), "column"]),
    (e, 5, 126, 1, [("values[0]", "values[1]"), "row"]),
    (f, 35, 21, 1, [("v16[0]", "v16[1]"), "hidden"]),
    (f, 35, 26, 0, [("old element", "new element"), "role"]),
])
