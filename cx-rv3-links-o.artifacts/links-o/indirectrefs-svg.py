"""Check both the lender arrow and the dot on the receiving name."""
from svg_replays import run

field = "field_through_box_2025"
arm = "geometry_1907/rv3_1907_1127_18_arrow_along_leg"
hop = "combos/nested_box_reborrow_disjoint_fields_and_mut_param"
odd = "known_bugs/1686_box_shared_across_read"
shared = ("immutable", "mutable")
mutable = ("mutable", "immutable")
other = ("receives", "loses", "borrowed for", "moved to")
result = ("now holds", "releases", " gets ", " loses ")
run([
    (field, 9, 3, 0, [("b.s", "b.x"), shared, other, "row", "source", "destination", "hidden"]),
    (field, 10, 9, 0, [("n.next", "n.val"), mutable, "row", "lane"]),
    (field, 11, 67, 1, [result, shared, "role", "row", "column", "hidden"]),
    (hop, 6, 3, 0, [("bb.a", "bb.b"), ("ra", "rb"), mutable, "source", "destination"]),
    (hop, 6, 5, 1, [result, mutable, "role", "lane"]),
    ("combos/reborrow_triggered_by_let_type_annotation", 3, 3, 0, [("*m", "m"), mutable, other, "role", "row", "lane"]),
    ("intj_d36_reference_copy", 3, 39, 1, [result, shared, "column", "row"]),
    ("p4_reference_segments", 19, 1, 0, [("**slot", "*slot"), mutable, "source", "destination", "hidden"]),
    ("rv3_write_targets", 13, 2, 1, [result, mutable, "role", "column"]),
    (arm, 6, 76, 0, [("else branch", "then branch"), ("*b", "b"), mutable, "source", "destination", "role"]),
    (arm, 6, 76, 1, [("else branch", "then branch"), result, "lane", "hidden"]),
    (odd, 3, 56, 0, [("On each pass", "When flag is false"), ("*b", "b"), "source", "lane"]),
    ("known_bugs/1686_match_unused_ref", 3, 38, 1, [("comparison is false", "comparison is true"), shared, "column", "lane"]),
])
