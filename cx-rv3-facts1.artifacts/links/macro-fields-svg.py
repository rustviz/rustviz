"""Edit independent root and field captions in the SVG, including empty vec!."""
from svg_replays import run

a = "boxed_closure_borrow_1104"
b = "combos/custom_drop_allows_disjoint_borrows_and_two_phase"
c = "combos/reborrow_two_phase_disjoint_vec_push"
d = "ctor_not_actor_873"
e = "geometry_1907/rv3_1907_1127_29_arrow_along_leg"
run([
    (a, 20, 1, 0, [("vec!", "format!"), "hidden", "role", "row"]),
    (a, 20, 2, 1, [("b.other", "b.n"), "lane", "column"]),
    (a, 20, 3, 1, [("moved", "copied"), "row", "hidden"]),
    (b, 9, 9, 0, [("with entries", "with name"), "lane", "column"]),
    (b, 9, 9, 1, [("moved", "copied"), "row", "hidden"]),
    (c, 8, 10, 0, [("owns", "borrows"), "role", "column"]),
    (c, 8, 10, 1, [("p.counts", "p.a"), "role", "hidden"]),
    (d, 8, 80, 0, [("with 0", "with 1"), "lane", "hidden"]),
    (d, 8, 80, 1, [("format!", "vec!"), "column", "row"]),
    (e, 6, 45, 0, [("format!", "vec!"), "column", "lane"]),
    (e, 6, 45, 1, [("p.a", "p.b"), "role", "row"]),
    ("bkfix3_review", 22, 63, 0, [("Stack", "Other"), "hidden", "row"]),
    ("p4_iterator_storage", 28, 9, 1, [("moved", "copied"), "column", "lane"]),
])
