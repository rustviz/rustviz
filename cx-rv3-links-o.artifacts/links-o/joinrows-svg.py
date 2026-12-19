"""At the closing row, retain the particular history and its loan subject."""
from svg_replays import run

loops = "shapes/str8_loop_repoint_bottom_read_top"
history = "joined_call_histories_1884"
possible = ("possible ", "")
closing = ("After the loop", "On each pass")
named = ("created for r", "created for z")
tracking = ("stops tracking", "keeps tracking", "ends", "continues")
run([
    (loops, 5, 30, 0, [possible, closing, named, tracking, "row", "role", "lane", "column", "hidden"]),
    (loops, 6, 42, 0, [possible, ("created for w", "created for v"), ("*r", "r"), "column", "hidden"]),
    (loops, 6, 44, 0, [("of *r here", "of *s here", "of *r ends", "of *s ends"), closing, "lane", "row"]),
    ("p4_iterator_review", 23, 65, 0, [possible, ("of a", "of b"), closing, "lane", "column"]),
    ("fx1_intu10_followups", 25, 44, 0, [("the immutable", "the mutable"), closing, "row", "role"]),
    ("fx1_intu10_followups", 25, 43, 0, [possible, tracking, "hidden"]),
    (history, 5, 49, 0, [possible, tracking, ("third", "another"), "column", "hidden"]),
    (history, 8, 36, 0, [named, possible, tracking, "lane", "no-lane", "role", "column", "row"]),
    ("loop_break_call_arg", 3, 38, 0, [("*ra", "ra"), possible, "lane", "row"]),
    ("loop_break_call_arg", 6, 41, 0, [("created for re", "created for rf"), tracking, "row", "hidden"]),
    ("shapes/str8_match_arm_after_continuation", 5, 79, 0, [possible, ("of b", "of a"), "column", "row"]),
])
