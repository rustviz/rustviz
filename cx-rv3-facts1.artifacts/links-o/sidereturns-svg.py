"""Challenge the selected exit, its physical branch and exact hover."""
from svg_replays import run

resource = ("is dropped", "is retained", "Resource dropped", "Resource retained")
lexical = ("goes out of scope", "stays in scope", "leaves scope", "stays in scope")
literal = "unreachable_return_after_break_1935"
nested = "known_bugs/1796_dead_loan_maybe_repoint"
rebox = "rv3_issues/1743_return_if_rebox"
wrong = ("constant tests false", "constant tests true")
predict = ("When the Boolean constant tests false", "The Boolean constant tests false so this path runs")
run([
    ("breakless_loop_return_1041", 6, 19, 0, [("c is false", "c is true"), resource, "row", "column", "lane", "hidden"]),
    ("return_in_loop_1020", 5, 75, 0,
     [("this iterator", "the value"), ("is_empty() is false", "is_empty() is true"), "lane", "role", "row"]),
    ("return_in_loop_1020", 5, 97, 0, [("s.is_empty", "t.is_empty"), resource, "column", "role", "hidden"]),
    (literal, 6, 46, 0, [wrong, predict, resource, "column", "lane", "row", "role"]),
    (literal, 6, 54, 0, [("goes out of scope", "stays in scope"), wrong, "lane", "hidden"]),
    (literal, 6, 76, 0, [predict, resource, "column", "hidden"]),
    (literal, 6, 56, 0, [("goes out of scope", "stays in scope"), predict, "row", "lane"]),
    (nested, 4, 33, 0, [lexical, ("d is false", "d is true"), "source", "column"]),
    (nested, 4, 34, 0, [resource, ("c is true", "c is false"), "column", "lane", "row"]),
    (nested, 4, 137, 0, [resource, ("d is false", "d is true"), "role", "lane", "hidden"]),
    ("p4_conditional_joins", 11, 17, 0, [lexical, ("c is true", "c is false"), "lane", "role", "column"]),
    (rebox, 3, 32, 0, [wrong, predict, ("allocation", "value"), ("destructor", "constructor"),
                        "hidden", "column", "row", "lane"]),
    (rebox, 3, 15, 0, [("old value", "new value"), ("c is true", "c is false"), "hidden", "lane", "column"]),
    ("rv3_issues/1787_box_emptied_return_if", 3, 17, 0,
     [("early is true", "early is false"), ("destructor", "constructor"), ("c is true", "c is false"), "source", "lane"]),
])
