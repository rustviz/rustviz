"""Exercise both styles and the physical failed leg in actual panels."""
from svg_replays import run

run([
    ("holder_scrutinee_1447", 6, 34, 0, [("When Rust matches None", "When Rust matches Some"), "hidden", "lane", "row", "role", "column"]),
    ("else_if_chain_in_left_arm_1539", 7, 11, 0, [("of o", "of y"), "row", "lane", "hidden"]),
    ("cn1_census_producers", 12, 20, 0, [("When Rust matches None", "When Rust matches Some"), "column", "role", "lane"]),
    ("let_else_borrow_end_1408", 6, 16, 0, [("borrow of o", "borrow of s"), "role", "row"]),
    ("diverging_field_holder_1884", 7, 13, 0, [("c is false", "c is true"), "row", "hidden", "lane"]),
    ("downgraded_ref_unused_end_1571", 5, 16, 0, [("is false", "is true"), "lane", "column", "hidden"]),
    ("edition2024/cn2w2_producers_batch_b", 25, 15, 0, [
        ("created for m", "created for x"), ("c is true", "c is false"), "lane", "row", "role"]),
    ("pattern_ref_into_call_lenders_1368", 12, 37, 0, [("of a1", "of b1"), "hidden", "row", "column"]),
    ("rv3_issues/1609_else_if_bool_no_else_b", 3, 14, 0, [
        ("a is false", "a is true"), ("b is false", "b is true"), "lane", "role"]),
])
