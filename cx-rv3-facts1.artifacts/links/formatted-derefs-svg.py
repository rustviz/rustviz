"""Mutate a formatted dereference and the call-specific end."""
from svg_replays import run

a = "manually_drop_by_hand"
b = "manually_drop_local"
c = "manually_drop_maybe_moved_1147"
method = ("println!", "print!")
run([
    (a, 7, 7, 0, [("*md", "md"), method, "role", "column"]),
    (a, 7, 8, 0, [("ends", "continues"), "hidden", "lane"]),
    (b, 7, 4, 0, [("for *md", "for *mo"), "role", "row"]),
    (b, 8, 10, 0, [method, "hidden", "column"]),
    (b, 8, 81, 0, [("h.a", "h.b"), method, "row", "role"]),
    (b, 8, 82, 0, [("*h.a", "h.a"), "column", "lane"]),
    (b, 8, 83, 0, [("ends", "continues"), "hidden"]),
    (c, 16, 10, 0, [("true", "false"), method, "no-lane", "row"]),
    (c, 16, 11, 0, [("*mi", "*mo"), "role", "hidden"]),
    (c, 17, 32, 0, [("each pass", "last pass"), method, "row"]),
    (c, 17, 33, 0, [("ends", "continues"), "column", "lane"]),
])
