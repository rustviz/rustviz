from svg_replays import run

item = "arm_ref_handoff_1333"
arms = "field_two_lenders_arms_1354"
flag = "branch_holder_1435"
same = "branch_holder_lenders_1404"
double = "coerced_reborrow_end_1369"
call = "known_bugs/1604_field_two_lender_repoint"
yes = ("true", "false")
borrow = ("immutable reference", "mutable reference")
write = ("mutable reference", "immutable reference")
payload = ("Some payload", "None payload")
value = ("the value behind", "the value beside", "The value behind", "The value beside")
run([
    (item, 3, 8, 0, [("requires mut", "does not require mut"), "hidden"]),
    (item, 3, 8, 2, [payload, ("to s", "to z"), "column"]),
    (item, 4, 8, 1, [("1 field", "2 fields"), "row"]),
    (flag, 6, 11, 0, [yes, "no-lane"]),
    (flag, 6, 9, 1, [yes, ("L48", "L47"), "role"]),
    (flag, 6, 10, 1, [payload, borrow, "no-lane"]),
    (flag, 6, 5, 1, [("false", "true"), ("to u", "to s"), "hidden"]),
    (flag, 12, 8, 2, [("Some arm", "None arm"), payload, "lane"]),
    (same, 9, 17, 0, [("s1", "s2"), "hidden"]),
    (same, 9, 16, 2, [("s1", "s2"), yes, "row"]),
    (same, 9, 21, 2, [("s2", "s1"), ("else branch", "first branch"), "column"]),
    (same, 9, 234, 0, [("m1", "m2"), yes, "hidden"]),
    (same, 9, 250, 1, [("L35", "L33"), ("d.a", "d.b"), "no-lane"]),
    (arms, 8, 16, 0, [("s2", "s1"), ("t.0", "t.1"), "no-lane"]),
    (arms, 8, 12, 1, [("t.0", "t.1"), ("L26", "L25"), "row"]),
    (arms, 8, 17, 1, [("s1", "s2"), ("other than 0", "other than 1"), "hidden"]),
    (arms, 8, 24, 1, [("0 arm", "1 arm"), write, "role"]),
    (double, 9, 11, 0, [value, "column"]),
    (double, 9, 14, 1, [("*gx4", "gx4"), ("h4.r", "h4.s"), "row"]),
    (double, 10, 11, 2, [("*gx5", "gx5"), borrow, "role"]),
    ("combos/enum_mut_ref_moved_into_enum_variant", 10, 10, 0, [("*dst", "dst"), yes, "no-lane"]),
    ("combos/enum_mut_ref_moved_into_enum_variant", 10, 10, 1, [("Buf payload", "Other payload"), "hidden"]),
    ("combos/struct_with_shared_ref_can_be_copy_mut_ref_cannot", 22, 22, 1, [("mw.0", "mw.1"), "column"]),
    ("reference_arm_privileges_1962", 14, 13, 1, [("**slot", "*slot"), ("L58", "L57"), "lane"]),
    ("rv3_issues/1662_arms_mixed_kinds_one_lender", 3, 18, 0, [("else branch", "true branch"), "row"]),
    (call, 12, 23, 0, [("longest", "longer"), ("h.r", "h.s"), "source", "destination"]),
    (call, 12, 14, 1, [("target of", "owner of"), ("longest", "longer"), "hidden"]),
    (call, 14, 23, 0, [("h.0", "h.1"), "role"]),
    (call, 22, 13, 0, [("pick", "pick2"), ("reborrow", "copy"), "row"]),
    (call, 22, 23, 1, [write, ("pick", "pick2"), "column"]),
    ("shared_ref_holding_mut_loan_1122", 18, 7, 1, [("downgrade", "upgrade"), "lane"]),
])
