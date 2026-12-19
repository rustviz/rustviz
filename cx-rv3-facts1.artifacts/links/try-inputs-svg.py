"""Change each part of a projected or returned question operand in the viewer."""
from svg_replays import run

boxed = "known_bugs/1699_try_projected_place"
branch = "try_in_branch"
run([
    (boxed, 4, 5, 0, [("Move from *moved", "Copy from *moved"), ("moved from *moved", "moved from moved"),
                      "lane", "role", "row", "column", "hidden"]),
    (boxed, 5, 8, 0, [("**nested", "*nested"), "hidden"]),
    (boxed, 9, 34, 0, [("**nested_copy", "*nested_copy"), "column"]),
    (boxed, 9, 52, 0, [("a copy of *shared", "a move from *shared"), "lane"]),
    (boxed, 14, 36, 2, [("After two ? operations succeed", "When ? succeeds"), ("location empty", "location full")]),
    (boxed, 14, 41, 2, [("next fails", "next succeeds"), "hidden"]),
    (boxed, 6, 17, 2, [("On the failure branch", "On the success branch"), "role", "column", "hidden"]),
    ("rv3_custom_try_value_flow", 18, 13, 2, [("early", "later"), "lane", "column"]),
    ("control_flow_try_1607", 5, 13, 2, [("failure branch", "success branch"), "row"]),
    ("fub3_reserved_end", 3, 42, 1, [("result is Err", "result is Ok"), "column"]),
    ("vfix1_closure_two_questions", 4, 78, 1, [("next fails", "next succeeds"), "role"]),
    ("vfix1_closure_question_in_map", 4, 92, 1, [("each pass", "every exit"), "lane", "hidden"]),
    (branch, 3, 20, 0, [("first", "last"), ("flag is true", "flag is false"), "role", "lane", "row", "hidden"]),
    (branch, 3, 20, 1, [("to s", "to t"), "role", "lane", "row", "hidden"]),
    (branch, 3, 20, 2, [("success payload", "error payload"), "role", "lane", "column", "hidden"]),
    (branch, 3, 45, 0, [("? fails", "? succeeds"), ("returns None", "returns Some")]),
    ("edition2024/rv3_1955_13", 6, 26, 0, [("last_mut", "first_mut"), "role", "row"]),
    ("edition2024/rv3_1955_13", 6, 26, 2, [("mutable", "immutable"), "column"]),
    ("combos/enum_try_op_after_partial_move", 10, 51, 1, [("matching Pair", "matching Other"), "lane"]),
])
