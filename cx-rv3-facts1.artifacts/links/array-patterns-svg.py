"""Exercise changed offsets, earlier loss and receiver on real drawing marks."""
from svg_replays import run

a = "slice_patterns_all_elems_1302"
b = "known_bugs/1711_struct_inner_moves"
c = "fx1_intu10_followups"
d = "combos/slice_pat_through_box_array_partial_move"
loss = ("can’t use", "can use", "No whole use", "Whole use")
run([
    (a, 3, 8, 0, [("arr[0]", "arr[1]"), "source", "destination", "hidden"]),
    (a, 3, 8, 1, [loss, "source", "row"]),
    (a, 3, 8, 2, [("arr[0]", "arr[1]"), "role", "column"]),
    (a, 3, 10, 1, [("arr[0]", "arr[1]"), "hidden", "lane"]),
    (a, 4, 15, 1, [("tri[1]", "tri[2]"), loss, "source"]),
    (a, 6, 15, 2, [("moved", "copied"), "hidden", "row"]),
    (b, 8, 2, 0, [("p.a", "p.q"), "source", "destination"]),
    (b, 8, 2, 1, [loss, ("p.a[0]", "p.a[1]"), "hidden"]),
    (b, 8, 1, 2, [("p.a", "p.q"), "lane", "role"]),
    (c, 21, 4, 0, [("(*b)[2]", "(*b)[1]"), "source", "row"]),
    (c, 21, 4, 1, [("(*b)[0]", "(*b)[2]"), loss, "role"]),
    (d, 3, 1, 2, [("(*arr)", "arr"), "column", "hidden"]),
    ("combos/enum_array_slice_pat_partial_consume", 9, 4, 0,
     [("tokens[3]", "tokens[2]"), "lane", "destination"]),
])
