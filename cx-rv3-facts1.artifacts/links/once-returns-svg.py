"""Change each target in both styles, including the function glyph."""
from svg_replays import run

a = "rv3_issues/1622_run_move_closure_returns_capture"
b = "edition2024/rv3_1955_closure_join"
c = "known_bugs/1623_fn_once_param_call"
d = "combos/closure_body_matches_captured_enum_with_or_pat"
e = "rv3_closure_review"
f = "rv3_call_relationships"
run([
    (a, 3, 4, 0, [("call to f", "call to g", "f’s", "g’s"), "destination", "role"]),
    (a, 3, 4, 1, [("FnOnce", "FnMut"), "source"]),
    (a, 3, 4, 2, [("moved", "copied"), "column"]),
    (a, 3, 4, 3, [('"f"', '"g"'), "hidden"]),
    (b, 3, 4, 0, [("return value", "argument", "returned", "discarded"), "row", "lane"]),
    (b, 3, 4, 1, [("Move", "Copy"), "destination"]),
    (c, 3, 4, 0, ["hidden", "source"]),
    (c, 3, 4, 3, ["role", "source"]),
    (d, 3, 16, 0, [("take_one", "take_two"), "source"]),
    (d, 3, 16, 1, [("closure", "other"), "hidden"]),
    (d, 3, 16, 2, [("can’t use", "can use", "Unusable", "Usable"), "row"]),
    (e, 13, 6, 0, [("return value", "input", "returned", "dropped"), "destination"]),
    (e, 13, 6, 1, [("from f", "from g"), "role"]),
    (e, 15, 8, 3, ["lane", "row"]),
    (f, 8, 8, 2, [("moved", "copied"), "hidden"]),
])
