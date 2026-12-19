"""Alter the chosen exit's visible path and its real SVG timeline."""
from svg_replays import run

both = ("both iterators", "either iterator")
single = ("runs out of items", "continues")
effect = (" ends", " starts")
wrong = ("borrow of ", "borrow of another ")
run([
    ("borrow_ends_from_facts_review", 4, 111, 0, [both, effect, wrong, "row", "lane", "column", "role", "hidden"]),
    ("shared_iter_loop_1081", 10, 239, 0, [both, ("created for q", "created for other"), effect, "row", "column"]),
    ("call_in_iter_loop", 3, 227, 0, [both, effect, wrong, "lane", "row"]),
    ("call_in_iter_loop", 3, 350, 0, [("L15", "L19"), effect, wrong, "row", "role", "column"]),
    ("call_in_iter_loop", 3, 460, 0, [("L19", "L15"), single, effect, "hidden"]),
    ("edition2024/progen_1906_review_iterator_reborrow", 3, 48, 0, [("true", "false"), ("iterator ends", "iterator starts"), effect, "no-lane", "lane", "row"]),
    ("if_branch_nested_decls", 3, 85, 0, [("true", "false"), effect, "lane", "no-lane", "row"]),
    ("rv3_iterator_item_1972", 4, 49, 0, [("After the loop", "Before the loop"), ("*xs", "xs"), effect, "row", "role"]),
    ("rv3_iterator_item_1972", 4, 119, 0, [single, effect, "column", "lane", "hidden"]),
    ("rv3_iterator_item_1972", 4, 254, 0, [single, wrong, effect, "row"]),
])
