"""Damage the rendered path, the fact and the location independently."""
from svg_replays import run

a = "edition2024/chain_last_use_borrow_end_1279"
b = "edition2024/chain_block_moves_ref_1262"
local = ("no more direct uses", "more direct uses")
caller = ("no further direct use", "another direct use")
none = ("matches None", "matches Some")
run([
    (b, 4, 8, 0, [local, none, "no-lane", "column", "role", "hidden", "row"]),
    (a, 7, 9, 0, [("Rust matches None", "matching Some then None"), "lane"]),
    (a, 7, 16, 0, [("matching Some then None", "Rust matches None"), "hidden"]),
    (a, 8, 19, 0, [("go is false", "go is true"), local, "row"]),
    ("edition2024/let_chain_use_before_end_1424", 4, 57, 0,
     [("matching Some then None", "matching Some then Some"), "column"]),
    ("edition2024/chain_multiline_split_1291", 11, 8, 0, [local, none, "no-lane"]),
    ("edition2024/two_ends_one_line_still_borrowed_1440", 5, 99, 0, [local, "no-lane"]),
    ("field_borrow_through_ref_1073", 10, 19, 0, [caller, none, "row", "no-lane", "hidden"]),
    ("issue_1909_block_binding", 3, 13, 0, [caller, none, "lane"]),
    ("combos/refcell_option_box_take_avoids_double_borrow", 4, 36, 0,
     [("taken.is_some() is false", "taken.is_some() is true"), "hidden"]),
    ("rv3_issues/1609_else_if_bool_no_else", 3, 13, 0, [("a is false", "a is true"), "lane"]),
    ("match_mut_ref_param_reborrow", 3, 4, 0, [("None arm", "Some arm"), "no-lane", "role"]),
    ("match_ref_param_reborrow", 3, 4, 0, [caller, "row"]),
    ("return_tail_tied_params", 5, 4, 0, [("other than 0", "other than 1"), caller, "column"]),
    ("rv3_issues/1739_repoint_both_nested_arms_mut", 3, 9, 0, [caller, "hidden", "no-lane"]),
])
