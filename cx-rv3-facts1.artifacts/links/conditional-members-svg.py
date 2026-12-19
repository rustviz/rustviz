"""The field arrow and the binding dot must name the same call on the same branch."""
from svg_replays import run

a = "rv3_facts_review_1850"
b = "edition2024/dead_else_review_1873"
run([
    (a, 17, 4, 0, [("true", "false"), ("p.a", "p.b"), "destination", "row"]),
    (a, 17, 7, 1, [("true", "false"), ("p.a", "p.b"), "column", "hidden"]),
    (a, 17, 5, 0, [("String::new", "String::from"), "lane", "role"]),
    (a, 17, 8, 1, [("p.b", "p.a"), "row", "lane"]),
    (a, 17, 18, 0, [("else branch", "if branch"), "destination", "hidden"]),
    (a, 17, 21, 1, [("else branch", "if branch"), "column", "role"]),
    (a, 17, 19, 0, [("p.b", "p.a"), "lane", "row"]),
    (a, 17, 22, 1, [("String::new", "String::from"), "hidden", "column"]),
    (b, 25, 12, 0, [("false", "true"), ("result.1", "result.0"), "destination", "role"]),
    (b, 25, 15, 1, [("L139", "L138"), ("before binding", "after binding", "at binding", "before binding"),
                    "row", "hidden"]),
])
