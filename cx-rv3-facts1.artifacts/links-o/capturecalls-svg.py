"""Remove the inner method, return, activation cue or receiver attachment."""
from svg_replays import run

cue = ("Inside the closure", "Outside the closure")
finish = ("ends", "starts")
until = ("until", "after")
run([
    ("closure_capture_arm_tail_1523", 6, 1, 0, [cue, ("len", "pop"), "lane", "role", "row"]),
    ("closure_in_arm_nested_if_1528", 4, 2, 0, [finish, "hidden", "column", "lane"]),
    ("closure_in_one_line_arm_1420", 10, 9, 0, [("captured s", "captured v"), "role", "row", "column"]),
    ("closure_arg_move_captures", 12, 5, 0, [cue, finish, "hidden", "lane", "column"]),
    ("closure_tuple_element_capture", 4, 1, 0, [("t.0", "t.1"), "row", "role", "lane"]),
    ("rv3_issues/1758_closure_two_field_captures", 7, 3, 0, [
        ("p.b", "p.a"), ("immutable", "mutable"), "hidden", "row", "column"]),
    ("closure_capture_arm_tail_1523", 4, 7, 0, [until, cue, "role", "hidden", "lane"]),
    ("combos/ed2024_two_closures_mut_borrow_disjoint_fields", 7, 7, 0, [
        ("p.a", "p.b"), ("push", "remove"), "column", "row", "lane"]),
    ("rv3_part_loan_titles", 22, 18, 0, [until, "hidden", "role", "column"]),
    ("edition2024/rv3_1954_short_circuit", 4, 1, 0, [
        ("starts here", "ends here", "borrowed", "moved"), ("get", "other"), "role", "lane", "column"]),
    ("rv3_1954_inline_calls", 23, 4, 2, [("set", "other"), cue, "hidden", "row", "lane"]),
])
