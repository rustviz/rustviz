from svg_replays import run

p = "destructure_assign_parts_1412"
run([
    (p, 14, 70, 1, [("p.a", "p.b"), "role", "column", "row"]),
    (p, 14, 72, 2, [("temporary", "reference"), "hidden"]),
    (p, 15, 50, 0, [("q.a", "q.b"), "lane", "row"]),
    (p, 16, 50, 3, [("tp.1", "tp.0"), "column", "hidden"]),
    (p, 18, 79, 1, [("x.len()", "y.len()"), "lane", "no-lane", "column"]),
    (p, 18, 81, 0, [("fields moved", "fields copied"), "no-lane", "row"]),
    (p, 18, 81, 3, [("r.b", "r.a"), "no-lane", "hidden"]),
    (p, 19, 96, 2, [("temporary", "borrow"), ("hold.n", "hold.r"), "column"]),
    ("combos/destr_assign_struct_rest_drops_ignored_rhs_field", 12, 8, 3,
     [("p.a", "p.b"), "role", "column"]),
])
