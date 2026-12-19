"""Damage each style of the shared dot, including an independent sibling."""
from svg_replays import run

run([
    ("dead_loan_note_sibling_branch_1153", 3, 29, 0, [
        ("possible mutable", "possible immutable"), ("of s", "of u"), "hidden", "lane", "column", "role", "row"]),
    ("arm_binding_value_1327", 9, 96, 0, [
        ("possible immutable", "immutable"), ("of t4", "of s4"), "lane", "hidden"]),
    ("borrow_target_types_q_occ", 8, 30, 0, [("*r", "r"), "column", "hidden", "lane"]),
    ("rv3_1921_drop_holder_overwrite", 10, 175, 0, [
        ("stops tracking", "continues tracking", " ends.", " continues."), "role", "column", "row"]),
    ("known_bugs/1677_drop_holder_rhs", 9, 95, 1, [("created for r", "created for a"), "hidden", "lane"]),
    ("aggregate_operand_loans_1657", 31, 135, 1, [("for formatting", "for output"), "lane", "hidden", "role"]),
    ("arm_binding_value_1327", 7, 76, 1, [("created for d2", "created for r2"), "row", "hidden"]),
])
