"""Mutate the two styles and the physical mark on real arm lanes."""
from svg_replays import run

run([
    ("outer_ref_end_in_match_arm", 3, 5, 0, [
        ("For values other than 1", "This branch runs"), "row", "column", "lane", "hidden"]),
    ("repoint_match_read_first_806", 3, 9, 0, [
        ("In the 1 arm", "In the _ arm"), ("of x", "of y"), "role", "lane", "hidden"]),
    ("assign_branch_reborrow_holder_1482", 11, 28, 0, [
        ("matches None", "matches Some"), ("w.o", "w"), "role", "column", "lane", "hidden"]),
    ("if_let_binding_borrow", 5, 8, 0, [
        ("When Rust matches None", "Rust matches None at runtime"), "lane", "column", "row", "hidden"]),
    ("field_write_return_in_line_1349", 6, 14, 0, [
        ("In the None arm", "In the Some arm"), ("for r", "for q"), "lane", "column", "row", "hidden"]),
    ("arm_value_after_early_exit_1501", 4, 5, 0, [
        ("For values other than 0", "For values equal to 0"), ("ends", "continues"), "column", "row", "hidden", "lane"]),
    ("combos/option_box_as_deref_mut_reborrows_inner", 3, 12, 0, [
        ("When Rust matches None", "When Rust matches Some"), ("ends", "continues"), "role", "lane", "column", "row", "hidden"]),
    ("edition2024/progen_1906_1127_45_sibling_holder", 3, 8, 0, [
        ("When Rust matches None", "When Rust matches Some"), ("ends", "continues"), "column", "row", "hidden", "lane"]),
    ("else_if_let_name_reuse", 3, 11, 0, [
        ("When Rust matches None", "When Rust matches Some"), ("ends", "continues"), "role", "lane", "column", "row", "hidden"]),
    ("field_moves_with_struct_1283", 8, 15, 0, [
        ("In the None arm", "In the Some arm"), ("ends", "continues"), "column", "row", "hidden", "lane"]),
    ("geometry_1907/rv3_1907_1127_04_arrow_along_leg", 3, 8, 0, [
        ("When Rust matches None", "When Rust matches Some"), ("ends", "continues"), "role", "lane", "column", "row", "hidden"]),
    ("known_bugs/1626_repoint_return_let_else", 4, 9, 0, [
        ("In the 1 arm", "In the 0 arm"), ("ends", "continues"), "role", "lane", "column", "row", "hidden"]),
    ("known_bugs/1626_repoint_return_let_else", 4, 7, 0, [
        ("In the _ arm", "In the 1 arm"), ("ends", "continues"), "column", "row", "hidden", "lane"]),
    ("known_bugs/1662_arm_loan_kinds", 4, 10, 0, [
        ("In the 1 arm", "In the 0 arm"), ("ends", "continues"), "column", "row", "hidden", "lane"]),
    ("ref_move_fields_2024", 6, 12, 0, [
        ("In the None arm", "In the Some arm"), ("ends", "continues"), "role", "lane", "column", "row", "hidden"]),
    ("rv3_issues/1567_match_reborrow_param_end_b", 3, 6, 0, [
        ("For values other than 1", "For values equal to 1"), ("ends", "continues"), "column", "row", "hidden", "lane"]),
    ("rv3_issues/1801_else_if_no_final_else_join", 3, 7, 0, [
        ("When Rust matches None", "When Rust matches Some"), ("ends", "continues"), "column", "row", "hidden", "lane"]),
])
