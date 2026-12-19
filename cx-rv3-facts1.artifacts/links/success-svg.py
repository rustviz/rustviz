"""Replay corruption on the real receiving binding or the prepared argument."""
from svg_replays import run

projected = "known_bugs/1699_try_projected_place"
both = "known_bugs/1736_try_call_arguments"
parse = "fub3_reserved_end"
run([
    (projected, 4, 13, 0, [("location empty", "location full"), ("? succeeds", "? fails"), "lane", "column"]),
    (projected, 9, 17, 0, [("a copy", "a move"), "role", "hidden"]),
    ("borrow_through_aggregate_1340", 47, 52, 0, [("success payload", "error payload"), "row"]),
    ("rv3_closure_call_results", 19, 17, 0, [("to z", "to w"), "hidden"]),
    (parse, 3, 32, (0, [120]), [("parse", "other")], 120),
    (parse, 3, 32, 0, [("success value for push", "success value for drop"),
                        "role", "row", "lane", "hidden", "column"]),
    (parse, 3, 68, 0, [("After two ? operations succeed", "When ? succeeds"), "role"]),
    (both, 4, 53, 0, [("_a in make", "_b in make"), ("After two ? operations succeed", "When ? succeeds"),
                      ("passes the prepared success value", "stores the prepared success value",
                       "success value goes to", "success value returns from"), "lane", "hidden"]),
    (both, 4, 71, 0, [("success value for", "error value for"), ("_b in make", "_a in make"), "column"]),
])
