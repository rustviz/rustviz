"""Real SVG edits: the kept sentence, and the rival's own sentence (PYTHONPATH=$A:$A/links:$O/links-o)."""
from svg_replays import run

run([
    ("borrow_ends_at_condition_exit_1525", 9, 55, 0, [("On this path, i", "i"), "hidden", "column", "row", "role"]),
    ("borrow_ends_at_condition_exit_1525", 9, 55, (0, [674]), [("x3.is_empty()", "x4.is_empty()"), "row"], 674),
    ("for_break_drops", 3, 85, 0, [("On this path, copy", "copy"), "lane"]),
    ("for_break_drops", 3, 85, (0, [58]), [("copy.is_empty()", "copy.len()")], 58),
    ("for_iterator_continue_outer", 3, 134, (0, [90]), [("s == &amp;quot;a&amp;quot;", "s == &amp;quot;b&amp;quot;")], 90),
])
