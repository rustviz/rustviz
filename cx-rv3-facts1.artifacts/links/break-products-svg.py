from svg_replays import run

f = "loop_break_destructure_init_1396"
run([
    (f, 4, 4, 0, [("make", "build"), (" in a temporary", " in the caller"), "hidden", "lane", "column"]),
    (f, 4, 13, 1, [("String", "Vec"), "row", "hidden"]),
    (f, 5, 4, 0, [("make", "other"), "column", "row"]),
    (f, 9, 4, 1, [("String::from", "String::new"), "role"]),
    (f, 10, 7, 0, [("String::from", "String::new"), "column", "hidden"]),
    (f, 10, 9, 1, [("String", "Item"), "column", "row"]),
    (f, 11, 7, 0, [("make", "wrong"), "role", "lane"]),
    (f, 12, 23, 0, [("is false", "is true"), ("temporary", "box"), "hidden"]),
    (f, 12, 23, 2, [("is false", "is true"), ("moved from s", "moved from i"), "role", "column"]),
    (f, 13, 4, 1, [("make", "other"), "lane", "row"]),
    (f, 14, 4, 0, [(" in a temporary", " in the caller"), "hidden"]),
])
