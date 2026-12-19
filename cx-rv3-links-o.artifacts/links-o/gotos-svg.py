"""Real SVG edits for loan ends on the only edge of a goto (PYTHONPATH=$A:$A/links:$O/links-o)."""
from svg_replays import run

run([
    ("arm_binding_value_1327", 7, 18, 0, [("In the Some arm", "In the None arm"), ("created for d2", "created for d3"),
                                         ("immutable borrow of s2", "mutable borrow of s2"),
                                         "hidden", "column", "row", "role", "lane"]),
    ("arm_join_boundaries_1966", 9, 24, 0, [("In the else branch", "In the then branch"), ("borrow of value", "borrow of valve"),
                                           "hidden", "row", "role", "lane"]),
    ("boxed_closure_borrow_1104", 10, 37, 0, [("borrow of self.n", "borrow of self.m"), "hidden", "row", "role"]),
    ("known_bugs/1715_nested_downgrade", 7, 58, 0, [("When ? takes the early exit", "When ? continues"), "hidden", "row"]),
])
