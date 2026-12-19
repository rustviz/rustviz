"""Alter the actual call label, the result, lane, lender or corresponding dot."""
from svg_replays import run

a = "arm_local_lender_outer_holder_1498"
b = "borrow_through_chain_1266"
c = "downgraded_ref_into_holder_1570"
d = "holder_occupancy_q_occ"
e = "rv3_issues/1732_choose_id_two_lenders"
f = "stored_inputs_1888"
run([
    (a, 3, 21, 0, [("Some", "None"), ("push", "pop"), "role", "hidden"]),
    (a, 5, 25, 0, [("x2", "x3"), ("as_str", "as_ref"), "column", "row"]),
    (a, 6, 17, 0, [("true", "false"), ("result", "other"), "lane"]),
    (a, 8, 17, 0, [("0 arm", "1 arm"), "row", "role"]),
    (b, 3, 42, 0, [("trim", "strip"), ("as_str", "as_ref"), "hidden", "column"]),
    (b, 3, 42, 1, ["role", "row"]),
    (c, 5, 19, 0, [("*r1", "*r2"), ("push", "pop"), "lane", "role"]),
    (c, 5, 19, 1, ["hidden", "column"]),
    (d, 5, 37, 0, [("choose", "pick"), ("push", "pop"), "row", "hidden"]),
    (d, 5, 37, 1, ["lane", "role"]),
    (e, 6, 42, 0, [("id", "other"), ("*r", "*s"), "column", "row"]),
    (e, 6, 42, 1, ["lane", "role"]),
    (f, 7, 45, 0, [("pick", "choose"), ("push", "take"), "hidden", "lane"]),
    (f, 7, 45, 1, ["role", "column"]),
])
