"""The caller must receive the field on this arm."""
from svg_replays import run

a = "early_return_field_1141"
b = "known_bugs/1666_struct_last_move_in_arms"
c = "combos/return_moves_one_field_while_dropping_disjoint_sibling"
d = "combos/let_else_partial_move_of_struct_field"
run([
    (a, 12, 11, 0, [("p.name", "p.bio"), "source", "row"]),
    (a, 12, 12, 1, [("c is true", "c is false"), ("ownership", "copy"), "no-lane"]),
    (a, 13, 14, 0, [("0 arm", "1 arm"), "role"]),
    (a, 13, 13, 1, [("q.name", "q.bio"), "hidden"]),
    (a, 14, 11, 0, [("t.0", "t.1"), "source"]),
    (a, 14, 12, 1, [("t.0", "t.1"), "column"]),
    (a, 15, 18, 0, [("inner.first", "inner.second"), "lane"]),
    (a, 15, 17, 1, [("inner.first", "other.first"), "role"]),
    (b, 10, 19, 0, [("d is true", "d is false"), "source"]),
    (b, 10, 20, 1, [("o.p.b", "o.p.a"), "no-lane"]),
    (b, 10, 18, 0, [("d is false", "d is true"), "row"]),
    (b, 10, 17, 1, [("o.p.b", "o.p.a"), "hidden"]),
    (c, 6, 5, 0, [("first is true", "first is false"), "source"]),
    (c, 6, 6, 1, [("p.a", "p.b"), "column"]),
    (d, 6, 3, 0, [("matches None", "matches Some"), "role"]),
    (d, 6, 4, 1, [("pair.b", "pair.a"), "no-lane"]),
])
