"""Replay reference pattern arrows, binding receipts and exact stops on the final SVG."""
from svg_replays import run

nested = "known_bugs/1585_unused_ref_binding_nested_return"
boxed = "combos/match_ref_mut_disjoint_fields_inside_nested_box"
label = "edition2024/assignment_review_p4"
shared = ("immutable", "mutable")
mutable = ("mutable", "immutable")
change = ("receives", "loses", "borrowed for", "moved to")
result = ("now holds", "releases", " gets ", " loses ")
bad = ("Some", "None")
lost = ("ends", "starts")
run([
    (nested, 6, 7, 0, [bad, shared, change, "row", "source", "destination", "role", "hidden"]),
    (nested, 6, 7, 1, [bad, shared, result, "row", "column", "lane", "hidden"]),
    (nested, 8, 7, 0, [bad, ("requires mut on t", "requires mut on a3"), "lane", "source"]),
    ("rv3_issues/1803_letchain_bool_between_refs", 4, 2, 0, [change, shared, "row", "lane"]),
    ("let_ref_deref_reborrow", 3, 3, 0, [("*r", "r"), shared, "source", "destination"]),
    (boxed, 6, 2, 0, [("bb.a", "bb.b"), mutable, "source", "destination", "lane"]),
    (boxed, 6, 4, 1, [result, shared, "row", "column"]),
    (label, 7, 3, 0, [("Label", "Other"), ("*self", "self"), shared, "destination"]),
    (label, 5, 43, 0, [("Label", "Other"), mutable, "source"]),
    (label, 5, 43, 1, [result, "column", "row"]),
    (label, 5, 43, 2, [lost, ("println!", "print!"), ("*self", "self"), "row", "column", "role", "hidden"]),
    ("p4_reference_segments", 24, 14, 2, [lost, ("Only", "Other"), mutable, "column", "lane"]),
])
