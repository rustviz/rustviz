"""Withdraw the kill, the continuing lifetime, the path or the attachment."""
from svg_replays import run

run([
    ("assign_block_reborrow_1486", 3, 51, 0, [
        ("through r ", "through x "), ("lifetime continues", "lifetime ends"), "row", "hidden", "column"]),
    ("assign_block_reborrow_1486", 5, 17, 0, [
        ("Rust stops tracking", "Rust keeps tracking", "Loan tracking", "Borrowing"), "lane", "role"]),
    ("assign_branch_reborrow_holder_1482", 11, 60, 0, [
        ("When c is true", "When c is false"), "role", "lane", "hidden"]),
    ("vfix2_block_reborrow_base_dies", 6, 10, 0, [("through q ", "through z "), "column", "row", "hidden"]),
    ("p4_reference_segments", 31, 12, 0, [
        ("Reassigning slot", "Reassigning x", "old slot", "old x"), "role", "lane", "row"]),
    ("known_bugs/1621_two_phase_reborrow", 4, 107, 0, [("lifetime continues", "lifetime ends"), "lane", "hidden"]),
    ("combos/list_cursor_mut_reborrow_loop", 12, 26, 0, [
        ("the old", "the new"), "column", "hidden", "lane", "row"]),
    ("vfix2_tree_insert_cursor", 7, 36, 0, [("is false", "is true"), "lane", "row", "role"]),
])
