"""The deciding test, chosen input, arrowless receipt and true destination."""
from svg_replays import run

a = "arm_value_after_early_exit_1501"
b = "labeled_block_value_1134"
c = "loop_break_reassign_drop"
d = "loop_break_several_receivers"
e = "nested_arm_store_1966"
f = "one_line_nested_fork_1278"
run([
    (a, 5, 13, 0, [("d is false", "d is true"), "no-lane", "hidden"]),
    (a, 5, 14, 3, [("String::new", "String::from"), "column", "row"]),
    (a, 5, 16, 4, [("In the else branch", "On this path"), "role", "lane"]),
    (b, 5, 8, 1, [("moved from d", "moved from e"), "no-lane", "row"]),
    (b, 5, 14, 3, [("c is false", "c is true"), "hidden", "column"]),
    (b, 5, 13, 5, [("from e", "from d"), "lane"]),
    (c, 5, 56, 0, [("a’s resource", "b’s resource", "a moved", "b moved"), "no-lane", "row"]),
    (c, 5, 58, 4, [("moved from b", "moved from a"), "no-lane", "hidden"]),
    (c, 5, 61, 2, [("When c is true", "When c is false"), "column", "lane"]),
    (d, 4, 58, 5, [("In the else branch", "On this path"), "hidden", "role"]),
    (d, 4, 54, 1, [("moved from a", "moved from b"), "no-lane", "row"]),
    (e, 4, 13, 0, [("b is true", "b is false"), "hidden", "lane"]),
    (e, 4, 14, 2, [("b is false", "b is true"), "no-lane", "row"]),
    (e, 4, 22, 5, [("String::from", "String::new"), "role", "column"]),
    (e, 4, 25, 6, [("In the else branch", "When a is true"), "row"]),
    (f, 8, 51, 0, [("c is true", "c is false"), "hidden", "column"]),
    (f, 8, 56, 4, [("d is true", "d is false"), "lane", "role"]),
    (f, 8, 59, 7, [("moved from h", "moved from g"), "hidden"]),
    (f, 8, 61, 8, [("d is false", "d is true"), "column", "row"]),
])
