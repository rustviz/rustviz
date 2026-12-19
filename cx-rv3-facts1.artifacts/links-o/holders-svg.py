"""Real SVG edits for loan ends named by their holder (PYTHONPATH=$A:$A/links:$O/links-o)."""
from svg_replays import run

run([
    ("aggregate_hold_end_1941", 5, 25, 0, [("created for pair.0", "created for pair.1"),
                                            ("borrow of a", "borrow of b"), "hidden", "column", "role", "row", "lane"]),
    ("aggregate_hold_end_1941", 5, 28, 0, [("when read returns", "here", "on return from read", "")]),
    ("element_box_field_borrow_1176", 7, 256, 0, [("used for e", "used for v"), ("mutable borrow", "immutable borrow"), "row"]),
    ("crfix2_iter_chain_holder", 3, 104, 0, [("used for first", "used for total"), "column"]),
])
