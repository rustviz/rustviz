"""Real SVG edits for loans ending on both outcomes of one branch (PYTHONPATH=$A:$A/links:$O/links-o)."""
from svg_replays import run

run([
    ("same_line_borrows_1529", 9, 27, 0, [(" on both paths.", "."), ("borrow of v ends", "borrow of w ends"),
                                         ("immutable borrow of v ends", "mutable borrow of v ends"),
                                         "hidden", "column", "row", "role", "lane"]),
    ("one_line_else_if_rows_1426", 3, 40, 0, [(" on both paths.", " on one path."), "hidden", "row", "role"]),
])
