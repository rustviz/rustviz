"""Select one side, lose its sibling, or alter the result at the join."""
from svg_replays import run

f = "conditional_literal_ctor_part_1267"
run([
    (f, 10, 7, 0, [("c is true", "c is false"), ("first", "second"), ("_t", "_x"), "row", "role"]),
    (f, 10, 6, 1, [("take", "other"), "source", "lane", "hidden"]),
    (f, 10, 7, 2, [("else branch", "if branch"), ("At the join", "Before the join"), "hidden"]),
    (f, 10, 11, 2, [("moved from i", "moved from h"), "column"]),
    (f, 10, 9, 3, [("take", "give"), "source", "role"]),
    (f, 11, 8, 0, [("c is false", "c is true"), ("push", "pop"), "column", "lane"]),
    (f, 11, 11, 1, [("push", "pop"), "source", "hidden"]),
    (f, 11, 9, 2, [("first", "second"), ("c is true", "c is false"), "row", "role"]),
    (f, 11, 13, 2, [("moved from j", "moved from k"), ("can’t use", "can use", "Unusable", "Usable")]),
    (f, 11, 10, 3, [("push", "pop"), "source", "lane"]),
])
