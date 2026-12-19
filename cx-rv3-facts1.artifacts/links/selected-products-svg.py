from svg_replays import run

p = "let_tuple_branch_value_1007"
q = "wt1_destructuring_lets"
run([
    (p, 3, 25, 0, [("When c is true", "When c is false"), "row", "role", "hidden"]),
    (p, 3, 25, 1, [("first field", "second field"), ("t.0", "t.1"), "column"]),
    (p, 3, 25, 3, [("else branch", "first branch"), "no-lane", "column"]),
    (p, 3, 25, 10, [("L13", "L12"), "hidden", "row"]),
    (q, 8, 6, 0, [("moved", "copied"), "no-lane", "lane"]),
    (q, 8, 6, 4, [("q.x", "q.y"), ("field x", "field y"), "column"]),
    (q, 9, 4, 0, [("When c is true", "When c is false"), "no-lane", "role"]),
    (q, 9, 4, 1, [("When c is false", "When c is true"), "hidden", "no-lane"]),
    (q, 9, 4, 7, [("v[1]", "v[0]"), ("element 1", "element 0"), "row"]),
])
