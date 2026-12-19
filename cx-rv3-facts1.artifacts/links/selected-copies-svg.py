"""Both source columns, the match or if arm, and the time of binding."""
from svg_replays import run

a = "ctor_cond_ref_value_1472"
b = "branch_local_ref_value_1453"
c = "ctor_cond_holder_1457"
run([
    (a, 3, 15, 0, [("n &amp;gt; 2", "n &amp;gt; 3"), ("in r.", "in q.", "from r.", "from q."), "row"]),
    (a, 3, 16, 1, [("payload of y", "payload of k"), "column"]),
    (a, 3, 21, 2, [("L20", "L21"), "role"]),
    (a, 3, 22, 4, [("else branch", "then branch"), ("copy of r", "copy of q"), "hidden"]),
    (a, 3, 30, 5, [("behind r", "behind q"), "lane"]),
    (a, 3, 32, 6, [("points to", "owns"), "row"]),
    (a, 5, 23, 0, [("2 arm", "3 arm"), "column"]),
    (a, 5, 24, 2, [("2 arm", "3 arm"), ("copy of rm", "copy of rn"), "hidden"]),
    (a, 5, 12, 3, [("other than 2", "other than 4"), "role"]),
    (a, 5, 11, 4, [("payload of ym", "payload of zz"), "row"]),
    (a, 5, 20, 5, [("behind rm", "behind rt"), "lane"]),
    (a, 5, 28, 6, [("L46", "L45"), "column"]),
    (b, 3, 227, 0, [("in q.", "in r.", "from q.", "from r."), "hidden"]),
    (b, 3, 233, 4, [("copy of q", "copy of r"), "role"]),
    (b, 3, 243, 6, [("L52", "L53"), "row"]),
    (c, 3, 181, 1, [("c is true", "c is false"), "column"]),
    (c, 3, 192, 5, [("behind r2", "behind r1"), "role"]),
    (c, 3, 194, 6, [("copy of r2", "copy of r1"), "hidden"]),
])
