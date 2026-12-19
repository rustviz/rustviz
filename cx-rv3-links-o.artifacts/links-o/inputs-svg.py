"""Actual SVG edits at rvalue inputs and on columns shared across branches."""
from svg_replays import run

run([
    ("alias_d_slot_raw", 5, 55, 0, [("in m.", "in another."), "row", "role", "hidden", "column"]),
    ("repoint_review", 16, 6, 0, [("direct use of r.", "direct use of q."), "lane", "row"]),
    ("rv3_return_provenance", 19, 89, 0, [("ast direct use", "ast indirect use"), "hidden", "role"]),
    ("vec_closure_cleanup_1779", 9, 2, 0, [("ast direct use", "irst direct use"), "column", "row"]),
    ("same_name_bindings_1400", 3, 34, 0, [("in e.", "in another."), "column", "lane", "role", "hidden"]),
    ("assign_branch_reborrow_holder_1482", 3, 50, 0, [
        ("This is the last direct", "When c is false, this is the last direct",
         "Last direct", "When c is false, last direct"), "column", "hidden", "row"]),
])
