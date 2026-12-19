"""Change the loss, destination or either component of the projected path."""
from svg_replays import run

a = "ctor_let_950"
b = "tuple_scrutinee_nested"
c = "or_pattern_tuple_scrutinee_nested"
d = "value_not_resource_1163"
run([
    (a, 14, 2, 0, [("moved", "copied"), ("temporary", "place"), "role", "row"]),
    (a, 14, 1, 2, [("from e", "from g"), ("first", "second"), "column", "hidden"]),
    (a, 14, 4, 3, [("tuple", "array"), "lane"]),
    (b, 3, 6, 0, [("temporary", "argument"), ("moved", "copied"), "column", "role"]),
    (b, 3, 5, 2, [("from b", "from c"), "lane", "hidden"]),
    (b, 3, 10, 3, [("second", "first"), "destination", "role"]),
    (b, 3, 6, 4, [("first", "third"), "row", "column"]),
    (c, 4, 6, 0, [("assignment to y", "assignment to z", "for y", "for z"), "lane", "hidden"]),
    (c, 4, 5, 2, [("from b", "from a"), "column", "row"]),
    (c, 4, 10, 3, [("first", "second"), "role", "source"]),
    (c, 4, 6, 4, [("second", "first"), "hidden", "role"]),
    (d, 17, 4, 0, [("temporary", "argument"), "row", "role"]),
    (d, 17, 8, 2, [("first", "second"), ("from s", "from t"), "column", "lane"]),
])
