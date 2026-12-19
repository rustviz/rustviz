"""Project to the callable and follow the independent result arrow."""
from svg_replays import run

a = "closure_field_call_once"
b = "rv3_issues/1704_fnonce_field_and_arg_reassign"
c = "rv3_issues/1730_fnonce_field_partly_moved"
run([
    (a, 6, 7, 0, [("All fields", "Some fields"), "role"]),
    (a, 6, 6, 1, [("h.f", "h.g"), "row"]),
    (a, 6, 10, 2, [("closure", "other"), "source", "destination"]),
    (a, 6, 7, 3, [("h.f", "h.g"), "hidden"]),
    (a, 6, 9, 4, [("h.f", "h.g"), "destination", "lane"]),
    (a, 6, 9, 5, [("String", "Vec"), "column"]),
    (b, 5, 10, 0, [("All fields", "Some fields"), "column"]),
    (b, 5, 9, 1, [("Move", "Copy"), "role"]),
    (b, 5, 13, 2, [("FnOnce", "FnMut"), "hidden"]),
    (b, 5, 10, 3, [("h.f", "h.z"), "source"]),
    (c, 7, 6, 0, [("p.f", "p.z"), ("c is true", "c is false"), "no-lane"]),
    (c, 7, 5, 1, [("c is true", "c is false"), "no-lane"]),
    (c, 7, 9, 2, [("p.f", "p.z"), "source"]),
    (c, 7, 6, 3, [("p.f", "p.z"), "row"]),
    (c, 7, 8, 0, ["hidden"]),
    (c, 7, 8, 2, ["destination"]),
    (c, 7, 8, 4, [("p.f", "p.z"), ("c is true", "c is false"), "destination"]),
    (c, 7, 8, 5, [("String", "Vec"), "hidden"]),
])
