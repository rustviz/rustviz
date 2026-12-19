"""Two calls with the same root and row, and opposing match arms."""
from svg_replays import run
from covered_strokes import obscured

a = "issue_1909_review_drop"
b = "rv3_issues/1773_fn_starts_on_previous_fn_end"
c = "struct_last_field_moved_in_arms_1541"
d = "known_bugs/1595_struct_arm_parts_moved"
obscured(c, 11, 8, 2)
run([
    (a, 4, 4, 0, [("tests true", "tests false"), ("p.0", "p.1"), "source", "hidden"]),
    (a, 4, 3, 1, [("p.0", "p"), ("move", "copy"), "role", "column"]),
    (a, 5, 9, 2, [("tests true", "tests false"), ("from p to", "from p.0 to"), "row"]),
    (a, 5, 11, 3, [("p may have", "q may have"), "lane"]),
    (a, 5, 13, 0, [("tests false", "tests true"), ("p.1", "p.0"), "destination"]),
    (a, 5, 15, 1, [("to drop", "to keep"), "row", "hidden"]),
    (b, 6, 1, 0, [("ff.a", "ff.b"), ("Move", "Copy"), "row", "role"]),
    (b, 6, 4, 1, [("ff.a", "ff.b"), ("ff.b", "ff.a"), "hidden", "lane"]),
    (b, 7, 2, 0, [("ff.b", "ff.a"), "source", "hidden"]),
    (b, 7, 2, 1, [("ff.a", "ff.b"), "row"]),
    (c, 11, 6, 0, [("other than 0", "other than 1"), "destination", "lane"]),
    (c, 11, 5, 1, [("q.a", "q.b"), "no-lane", "column"]),
    (c, 11, 8, 2, [("q.b", "q.c"), "role", "row"]),
    (c, 11, 10, 1, [("0 arm", "1 arm"), "no-lane"]),
    (c, 11, 12, 2, [("q.a", "q.b"), "lane"]),
    (d, 49, 17, 0, [("c is true", "c is false"), ("sl.a", "sl.b"), "hidden"]),
    (d, 49, 19, 1, [("to drop", "to keep"), "column", "lane"]),
    (d, 49, 16, 2, [("sl.b", "sl.a"), "role"]),
])
