"""Change either half of the assignment or the condition selecting it."""
from svg_replays import run

a = "edition2024/chain_block_if_1287"
b = "edition2024/if_let_chain_assign_no_else"
c = "combos/cond_init_generic_param_used_twice_only_if_copy"
d = "edition2024/if_let_chain_nested_effects"
run([
    (a, 7, 12, 0, [("from a to z", "from y to z"), ("matching Some", "matching None"), "lane", "destination"]),
    (a, 7, 13, 1, [("copy of a", "copy of y"), "hidden", "no-lane", "row"]),
    (a, 9, 15, 0, [("a initialized", "z initialized", "stays initialized", "is gone"), "hidden", "role"]),
    (a, 9, 14, 1, [("an i32", "an i64"), "lane", "column"]),
    (b, 3, 8, 0, [("matches Some", "matches None"), "source", "row"]),
    (b, 3, 7, 1, [("use s", "use z", "s moved", "z moved"), "role", "no-lane"]),
    (b, 3, 10, 2, [("old value in z", "old value in s"), ("moved from s", "moved from t"), "column", "hidden"]),
    (c, 5, 6, 0, [("from a", "from b"), ("is true", "is false"), "hidden", "lane"]),
    (c, 5, 10, 1, [("use a", "use b", "a moved", "b moved"), "column", "role"]),
    (c, 5, 19, 2, [("moved from b", "moved from a"), ("else branch", "if branch"), "row", "no-lane"]),
    (d, 4, 13, 0, [("copy from a", "move from a"), "source", "hidden"]),
    (d, 4, 14, 1, [("matching Some", "matching None"), "column", "role"]),
])
