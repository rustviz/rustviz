"""Check withdrawal of coverage on modified rendered marks."""
from links.svg_replays import run

run([
    ("combos/or_pat_inside_let_chain", 3, 38, 0,
        [("both paths", "this path"), ("x goes", "y goes"), "row", "role", "column", "hidden", "lane"]),
    ("combos/let_chain_with_nested_match_in_condition", 3, 34, 0, [("dropped.", "retained.")]),
    ("edition2024/closure_keeps_param_borrow_1419", 3, 65, 0, [("out of scope", "unused")]),
    ("edition2024/let_chain_join_before_if_1460", 5, 70, 0, [("x3 goes", "x2 goes")]),
    ("edition2024/rv3_1955_13", 6, 98, 0, [("paths.", "paths. Resource dropped.")]),
    ("match_guard_temporary_1167", 5, 54, 0, [("both paths", "one path")]),
    ("p4_note_review", 7, 35, 0, [("x goes", "y goes")]),
    ("loop_value_returned_1171", 4, 13, 0, [("true,", "false,")]),
    ("loop_value_returned_1171", 4, 14, 0, [("false,", "true,")]),
])
