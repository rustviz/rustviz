"""Mutate both real pointer marks in the rendered panels."""
from svg_replays import run

run([
    ("advanced_deref", 3, 4, 0, [("requires mut on y", "requires mut on z"),
                                 ("to y (", "to x (", "y borrowed", "x borrowed"),
                                 "source", "destination", "lane", "hidden", "row", "role"]),
    ("advanced_deref", 3, 4, 1, [("mutable reference", "immutable reference"),
                                 ("z now", "x now", "z gets", "x gets"),
                                 "hidden", "column", "row", "role", "lane"]),
    ("coerced_reborrow_arrow_926", 6, 5, 0, [("*ge", "ge"), "hidden"]),
    ("intj_d36_reference_copy", 3, 25, 0, [("immutable", "mutable"), "destination"]),
    ("assign_branch_mut_ref_arms_1393", 3, 24, 0, [("When s.len()", "When t.len()"), "row"]),
    ("assign_branch_mut_ref_arms_1393", 3, 24, 1, [("When s.len()", "When t.len()"), "hidden"]),
])
