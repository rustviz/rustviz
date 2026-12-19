"""Check both sides of the question, including expressions on adjacent rows."""
from svg_replays import run

call = "try_after_fnonce_call_1136"
partial = "try_partial_move_1184"
get = "try_no_drop_glue_1137"
closure = "checked_only_join_1929"
run([
    (call, 4, 15, 0, [("bar", "other"), "source", "column"]),
    (call, 4, 24, 1, [("success value", "residual"), "hidden", "row"]),
    (call, 4, 16, 2, [("result is Err", "result is Ok"), "lane"]),
    (call, 6, 61, 1, [("three ?", "two ?"), "role"]),
    (call, 6, 72, 2, [("next fails", "next succeeds"), "hidden"]),
    (call, 9, 19, 1, [("c is true", "c is false"), "lane"]),
    (call, 9, 21, 0, [("c is true", "c is false"), "source"]),
    (call, 11, 23, 0, [("operator", "argument"), "row"]),
    ("known_bugs/1136_try_after_fnonce", 4, 15, 1, [("succeeds", "fails"), "role"]),
    (get, 12, 187, 1, [("L42", "L45"), "source"]),
    (get, 12, 205, 2, [("L42", "L45"), "column"]),
    (get, 12, 188, 0, [("On each pass", "After the loop"), "hidden"]),
    (partial, 10, 18, 2, [("option is None", "option is Some"), "column"]),
    (partial, 10, 39, 2, [("one ?", "two ?"), "source"]),
    (partial, 10, 41, 1, [("two ?", "three ?"), "row"]),
    (partial, 11, 23, 0, [("bar", "other"), "hidden"]),
    (partial, 12, 14, 1, [("copies", "moves", "copy from", "move from"), "lane"]),
    ("union_maybe_uninit_drops_1146", 21, 25, 0, [("get", "make"), "role"]),
    (closure, 9, 15, 0, [("stop", "other"), "column"]),
    (closure, 9, 24, 3, [("success value", "failure value"), "source"]),
    ("lf2_closure_never_returns", 6, 15, 2, [("option is None", "option is Some"), "lane"]),
    ("lf2_closure_never_returns", 6, 17, 5, [("stop", "other"), "hidden"]),
])
