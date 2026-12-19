from svg_replays import run

arms = "one_line_arm_rows_1187"
nested = "destructuring_assign_branches_1253"
run([
    (arms, 4, 10, 0, [("c is true", "c is false"), ("assignment to b", "assignment to a",
                     "temporary for b", "temporary for a"), "column", "row", "lane"]),
    (arms, 4, 18, 0, [("else branch", "then branch"), ("String::new", "Vec::new"), "hidden", "role"]),
    (arms, 4, 26, 2, [("moved from g", "moved from h"), ("second field", "first field"), "column"]),
    (arms, 4, 19, 0, [("has moved", "was copied", "h moved", "h copied"), "role", "row"]),
    (arms, 6, 17, 2, [("1 arm", "2 arm"), "lane", "column"]),
    (nested, 4, 13, 0, [("1 arm", "0 arm"), "lane", "no-lane", "hidden"]),
    (nested, 5, 22, 2, [("d is true", "d is false"), ("moved from t", "moved from s"), "column"]),
    (nested, 5, 45, 6, [("prepares the result", "drops the result", "prepared in", "dropped in"),
                        ("d is false", "d is true"), "row", "role"]),
    (nested, 5, 32, 2, [("String::new", "Vec::new"), "column"]),
    ("value_if_arm_reads_then_yields_1410", 11, 52, 2, [("L96", "L95"), "row", "lane"]),
])
