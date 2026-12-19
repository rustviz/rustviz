"""Withdraw each part of the scrutinee proof on the final SVG."""
from svg_replays import run

many = "known_bugs/1638_borrow_ref_scrutinee"
fields = "match_on_borrow_binding_1235"
mutable = ("a mutable reference", "an immutable reference")
shared = ("an immutable reference", "a mutable reference")
start = ("immutable borrow", "mutable borrow", "(immutable)", "(mutable)")
run([
    (many, 3, 5, 0, [("requires mut on r", "requires mut on n"), "hidden", "row"]),
    (many, 3, 6, 2, [("reference to r", "reference to n"), "lane", "column"]),
    (many, 3, 30, 0, [start, "role"]),
    (many, 3, 31, 1, [shared, "source"]),
    (many, 3, 43, 1, [mutable, "hidden", "row"]),
    (many, 3, 60, 2, [("reference to r", "reference to round"), "column"]),
    (many, 3, 82, 0, [("requires mut on r", "requires mut on last"), "hidden"]),
    (many, 7, 10, 0, [("h.r", "h.other"), "source", "row"]),
    (fields, 5, 4, 1, [shared, "column"]),
    (fields, 5, 56, 2, [("reference to t", "reference to s"), "role"]),
    (fields, 5, 278, 2, [("p.name", "p.other"), "lane"]),
    ("ref_column_styles_1860", 3, 5, 0, [start, "hidden"]),
    ("rv3_issues/1811_irrefutable_while_let", 3, 5, 1, [mutable, "row"]),
])
