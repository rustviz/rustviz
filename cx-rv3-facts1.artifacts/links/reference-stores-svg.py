"""The last use, written dereference and origin of a new reference."""
from svg_replays import run

a = "iter_mut_holder_1399"
b = "alias_d_nested"
c = "alias_d_via"
d = "pointer_into_holder_1382"
e = "fubatch1_rt38_shared_of_mut_vs_mut_of_shared"
run([
    (a, 3, 51, 0, [("*el", "*next"), ("writes", "reads", "written", "read"), "column"]),
    (a, 3, 51, 3, [("t1", "t2"), "source", "destination"]),
    (a, 5, 135, 1, [("On each pass", "After the loop"), ("current", "old"), "row"]),
    (a, 5, 135, 3, [("each pass", "exit"), "hidden"]),
    (a, 6, 159, 0, [("Some arm", "None arm"), ("*e2", "*e3"), "role"]),
    (a, 6, 159, 3, [("Some arm", "None arm"), "source"]),
    (a, 6, 509, 2, [("t1", "a1"), "lane"]),
    (b, 8, 31, 0, [("**z", "*z"), ("immutable", "mutable"), "column"]),
    (b, 8, 31, 3, [("of t", "of other", "t borrowed", "other borrowed"), "row"]),
    (c, 8, 25, 2, [("**z", "**w"), "role", "hidden"]),
    (c, 8, 25, 3, [("immutable", "mutable"), "destination"]),
    (d, 6, 43, 0, [("t1", "t2"), ("last direct", "first direct", "Last direct", "First direct"), "row"]),
    (d, 6, 43, 3, [("t1", "t2"), "lane"]),
    (e, 3, 80, 0, [("*mut_of_shared", "*shared_of_mut"), "hidden"]),
    (e, 3, 80, 3, [("immutable", "mutable"), "destination"]),
])
