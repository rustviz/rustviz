"""Replay edits to the receiver, either branch and the intervening read."""
from svg_replays import run

combo = "combos/try_op_inside_two_phase_method_arg_cancels_reservation"
run([
    ("fub3_reserved_end", 3, 7, 0, [("requires mut on out", "requires mut on x"), "row", "role"]),
    ("fub3_reserved_end", 3, 7, 1, [("When ? takes the early exit", "When ? succeeds"), "column"]),
    ("fub3_reserved_end", 3, 1, 2, [("After two ? operations succeed", "When ? fails"), "lane"]),
    ("fub3_reserved_end", 4, 57, 0, [("On each pass", "After the loop"), "hidden"]),
    ("fub3_reserved_end", 4, 57, 1, [("where ? fails", "where ? succeeds"), "hidden", "lane", "role"]),
    ("fub3_reserved_end", 4, 57, 2, [("where ? succeeds", "where ? fails"), "hidden", "row"]),
    ("vfix1_closure_two_questions", 4, 9, 1, [("mutable borrow of out", "mutable borrow of x"), "row"]),
    ("vfix1_closure_question_in_map", 4, 1, 2, [("where ? succeeds", "where ? fails"), "lane", "column"]),
    ("rv3_issues/1760_try_in_push_str_arg", 3, 27, 1, [("mutable borrow of s", "mutable borrow of x"), "hidden"]),
    ("try_reassign_1151", 12, 2, 2, [("push_str", "push"), "lane"]),
    ("call_arg_before_try_1195", 10, 33, 1, [("and the next fails", "and the next succeeds"), "hidden"]),
    (combo, 3, 49, 1, [("len", "count"), "row", "role"]),
    (combo, 3, 49, 3, [("When ? succeeds", "When ? fails"), "column", "hidden"]),
])
