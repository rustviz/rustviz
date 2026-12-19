"""Move or hide the return arrow, and change only one of the two receipts."""
from svg_replays import run

run([
    ("downgrade_through_call_1510", 6, 1, 0, [
        ("immutable", "mutable"), ("return value", "scratch slot"), ("*s", "s"),
        "row", "lane", "source", "destination", "role", "hidden"]),
    ("known_bugs/1715_nested_downgrade", 3, 1, 0, [("*s", "*t"), "hidden"]),
    ("stored_inputs_1888", 3, 10, 0, [("flag is true", "flag is false"), "row", "destination"]),
    ("borrow_wording_review_1909", 21, 14, 0, [("x₂", "x"), "source", "role"]),
    ("join_after_early_exit", 8, 8, 0, [("mutable", "immutable"), "hidden", "row", "lane"]),
    ("join_after_early_exit", 8, 20, 0, [("is false", "is true"), "source"]),
    ("call_reborrow_kinds", 4, 1, 0, [("*x", "*y"), ("reborrow", "move"), "hidden", "row", "role"]),
    ("call_reborrow_kinds", 4, 5, 0, [("mutable", "immutable"), "lane", "source", "destination"]),
    ("edition2024/opaque_fork_end_1884", 7, 6, 0, [("reborrow", "move"), "hidden", "role"]),
])
