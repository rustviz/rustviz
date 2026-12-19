from svg_replays import run

a = "aggregate_hold_end_1941"
v = "rv3_issues/1750_if_arms_mixed_kinds"
run([
    (a, 13, 48, 0, [("possible", "definite"), ("borrow of b", "borrow of a"),
                    "row", "role", "column", "lane", "hidden"]),
    (a, 14, 72, 0, [("created for rb", "created for ra"), "row", "hidden"]),
    ("aggregate_operand_loans_1657", 17, 27, 0, [("possible mutable", "possible immutable"),
                                                ("borrow of *p", "borrow of p"), "column"]),
    ("rv3_facts_review_1833", 44, 27, 0, [("borrow of x", "borrow of y"), "role"]),
    ("p4_owner_segments_review", 17, 66, 0, [("pair.b", "pair.a"), "row", "lane"]),
    ("arm_binding_value_1327", 7, 75, 0, [(" created for d2", ""), "column"]),
    ("assign_branch_keeps_ref_1430", 3, 218, 0, [("is false and b.len()", "is true and b.len()")]),
    (v, 3, 30, 0, [("In the None arm", "In the Some arm"), "row"]),
    (v, 3, 36, 0, [("In the Some arm", "In the None arm"), "hidden"]),
    ("combos/enum_mut_ref_moved_into_enum_variant", 10, 33, 0, [("In the Buf arm", "In the Empty arm"), "lane"]),
    ("ctor_cond_assign_holder_1470", 8, 153, 0, [("After the loop", "Before the loop"), "hidden"]),
    ("branch_extended_temp_1397", 25, 70, 0, [("When d is false", "When d is true")]),
])
