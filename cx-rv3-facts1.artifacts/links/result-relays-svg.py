"""The second input, the outer slot and the guard's intermediate reference."""
from svg_replays import run

a = "edition2024/rv3_1969_00016"
b = "edition2024/rv3_1969_00108"
g = "match_guard_temporary_1167"
p = "edition2024/progen_1906_2711_remaining_02"
run([
    (a, 19, 209, 0, [("b in longest", "a in longest"), ("s2.len()", "s.len()"), "hidden"]),
    (a, 19, 209, 0, [("s in holder", "t in holder")]),
    (a, 19, 209, 1, ["lane", "row"]),
    (a, 19, 377, 0, [("_t in take_gen", "_t in other"), "column", "hidden"]),
    (a, 19, 383, 0, [("result of longest", "result of other", "longest’s result", "other’s result")]),
    (a, 19, 383, 1, ["role"]),
    (b, 9, 91, 0, [("s in len_opt", "s in holder"), "lane", "role"]),
    (b, 9, 91, 1, [("a in longest", "b in longest"), "column", "row"]),
    (b, 9, 91, 3, [("len_opt", "other"), "destination", "hidden"]),
    (p, 10, 44, 2, [("b in longest", "a in longest"), "hidden", "role"]),
    ("borrow_wording_1909", 11, 53, 0, [("value in wrap", "left in wrap"), "lane", "column"]),
    ("borrow_wording_1909", 11, 53, 3, [("right in choose", "left in choose"), "row"]),
    (g, 5, 17, 0, [("*s", "*r"), "hidden", "row"]),
    (g, 5, 20, 1, [("slice from s", "slice from t"), "column", "role"]),
    (g, 5, 21, 1, [("matches Some", "matches None")]),
    (g, 5, 21, 3, ["lane", "hidden"]),
])
