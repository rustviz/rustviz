"""A different result, position, receiving name or covered hover must fail."""
from svg_replays import run

f = "rv3_mf2_staging_occurrences"
g = "slice_destructure"
run([
    (f, 13, 10, 0, [("pair.0", "pair.1"), "column", "row"]),
    (f, 13, 27, 1, [("first field", "second field"), ("as_ptr", "as_mut_ptr"), "lane", "role"]),
    (f, 13, 23, 2, [("as_ptr", "len"), "hidden"]),
    (f, 13, 29, 3, [("second field", "first field"), "row", "hidden"]),
    (f, 14, 38, 1, [("as_ptr", "other"), "lane"]),
    (f, 14, 56, 3, [("return value", "argument"), "hidden", "row"]),
    (f, 16, 11, 0, [("as_ptr", "other"), "row", "role"]),
    (f, 16, 28, 1, [("result of as_ptr", "result of len"), ("a temporary", "a field"), "hidden", "column"]),
    (f, 16, 30, 3, [("pb", "pa"), ("raw pointer", "reference"), "row", "lane"]),
    (f, 18, 51, 1, [("pf", "pg"), "hidden", "column"]),
    (f, 18, 50, 2, [("as_ptr", "read"), "lane"]),
    (f, 18, 162, 0, [("h₂", "h"), "column"]),
    (f, 18, 184, 3, [("pk", "ph"), "row", "lane"]),
    (g, 3, 0, 0, [("element 0", "element 1"), "hidden", "column"]),
    (g, 3, 4, 1, [("element 1", "element 0"), ("String::from", "String::new"), "role", "lane"]),
    (g, 3, 10, 1, [("a temporary array", "a tuple"), "hidden", "row"]),
])
