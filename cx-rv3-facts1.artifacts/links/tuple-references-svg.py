"""The two references must not exchange sources, fields or arms."""
from svg_replays import run

a = "rv3_owner_lines_1852"
b = "two_refs_tuple"
c = "branch_destructure_lenders_1405"
d = "literal_elem_binding_1281"
run([
    (a, 11, 12, 0, [("When c is true", "When c is false"), "source", "hidden"]),
    (a, 11, 20, 1, [("In the else branch", "On this path"), "destination", "row"]),
    (a, 11, 23, 2, [("first field", "second field"), "column", "role"]),
    (a, 11, 14, 3, [("mutable", "immutable"), "lane", "source"]),
    (a, 11, 21, 4, [("of x", "of z", "x borrowed", "z borrowed"), "hidden"]),
    (a, 11, 24, 5, [("reference to y", "reference to x"), "column", "row"]),
    (b, 4, 2, 0, [("immutable", "mutable"), "destination", "hidden"]),
    (b, 4, 8, 1, [("reference to x", "reference to y"), "lane", "column"]),
    (b, 4, 4, 2, [("of x", "of y", "x borrowed", "y borrowed"), "source", "role"]),
    (b, 4, 10, 3, [("b now", "a now", "in b", "in a"), "row", "hidden"]),
    (c, 6, 119, 0, [("t1", "t2"), "hidden", "lane"]),
    (c, 6, 119, 2, [("In the else branch", "When c is true"), "column"]),
    (d, 10, 6, 0, [("immutable", "mutable"), "source"]),
    (d, 10, 6, 1, [("reference to t", "reference to x"), "column", "row"]),
])
