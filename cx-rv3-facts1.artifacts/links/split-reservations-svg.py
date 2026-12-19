"""Damage the opening row and the closing row of the same invocation."""
from svg_replays import run

a = "p4_reference_segments"
b = "reference_arm_privileges_1962"
c = "reference_two_phase_reservation_1861"
d = "stored_inputs_1888"
e = "rv3_part_loan_titles"
run([
    (a, 28, 2, 0, [("r.items", "r.other"), "role", "hidden"]),
    (a, 28, 0, 1, [("push", "pop"), ("mutable borrow", "immutable borrow"), "column", "lane"]),
    (b, 15, 3, 0, [("**slot", "*slot"), "column", "role"]),
    (b, 15, 19, 1, [("**slot", "*slot"), "row", "hidden"]),
    (c, 7, 2, 0, [("*r", "r"), "hidden", "lane"]),
    (c, 7, 0, 1, [("push", "take"), "column", "row"]),
    (c, 12, 14, 0, [("requires mut", "allows mut"), "column", "lane"]),
    (c, 12, 0, 1, [("mutably", "immutably", "Mutable borrow", "Immutable borrow"), "role", "row"]),
    (d, 7, 25, 0, [("call needs", "call has"), ("nested", "other"), "row", "role"]),
    (d, 7, 1, 1, [("push", "pick"), "column", "lane"]),
    (e, 24, 9, 0, [("*p.r", "*p.x"), "row", "hidden"]),
    (e, 24, 24, 1, [("replace", "read"), "role", "lane"]),
])
