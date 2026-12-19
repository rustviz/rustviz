"""Move the end, erase its lane, swap alternatives and change either caption."""
from svg_replays import run

small = "edition2024/progen_1906_1127_06_borrow_kind_mismatch"
run([
    (small, 3, 49, 0, [("L5", "L4"), ("is empty", "is nonempty"), "lane", "no-lane", "column", "row", "hidden"]),
    ("arm_local_lender_outer_holder_1498", 7, 54, 0, [("of s2", "of s1"), "role", "hidden"]),
    ("branch_mut_lend_move_1132", 4, 8, 0, [("0 arm", "1 arm"), ("for r", "for z"), "row", "hidden", "no-lane"]),
    ("for_break_borrow_end", 3, 262, 0, [("immutable", "mutable"), "role", "column", "lane"]),
    ("closure_in_arm_nested_if_1528", 5, 13, 0, [
        ("c is true and ", ""), ("matching Some", "matching None"), "hidden", "no-lane", "row"]),
    ("edition2024/chain_assigns_call_ref_1068", 4, 16, 0, [("for r", "for a"), ("Rust matches Some", "Rust matches None"), "lane", "no-lane", "column", "role"]),
])
