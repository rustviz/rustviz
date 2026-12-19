"""Re-dispatch the slice carrier after editing the precise occurrence."""
from svg_replays import run

calls = "rv3_call_result_projections"
arms = "arm_local_lender_outer_holder_1498"
run([
    (calls, 9, 23, 0, [("element 0", "element 1"), ("nonempty", "empty"), "row", "role", "hidden", "lane"]),
    (calls, 9, 23, 1, [("immutable", "mutable"), ("nonempty", "empty"), "column", "lane"]),
    (calls, 9, 36, 0, [("index 1", "index 0"), ("as_slice", "as_str"), "row", "hidden", "role"]),
    (calls, 9, 36, 1, [("immutable", "mutable"), "row", "role", "lane", "hidden"]),
    ("loan_returned_in_one_arm_1417", 11, 35, 0, [("_rest", "_head"), "row", "lane"]),
    ("rv3_issues/1606_two_bindings_one_arm_dot", 3, 24, 0, [("slice returned", "array returned"), "hidden"]),
    (arms, 7, 66, 0, [("v[..][0]", "v[..][1]"), ("x1", "x2"), "row", "column", "role", "hidden", "lane"]),
    (arms, 7, 69, 0, [("v[..][1..]", "v[..][..1]"), ("rest", "x1"), "row", "column", "role", "hidden", "lane"]),
    ("known_bugs/1566_arm_ref_copy_end", 6, 59, 0, [("x2", "x"), "hidden", "role"]),
    ("edition2024/progen_1906_index_receivers", 5, 59, 0, [("p.items", "p.other"), "lane", "column"]),
])
