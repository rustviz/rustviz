from svg_replays import run

cond = "ctor_cond_assign_holder_1470"
single = "ctor_ref_assign_875"
arm = ("When c is true", "When c is false")
other = ("else branch", "then branch")
source = ("reference to a", "reference to b")
pay = ("Some payload", "None payload")
mut = ("requires mut on a", "requires mut on b")
through = ("*r", "r")
run([
    (cond, 3, 67, 0, [arm, ("immutable", "mutable"), "hidden"]),
    (cond, 3, 66, 1, [arm, pay, source, "column"]),
    (cond, 3, 69, 2, [other, ("borrow of b", "borrow of a", "b borrowed", "a borrowed"), "lane"]),
    (cond, 3, 68, 3, [other, ("payload of q", "payload of h"), "row"]),
    (cond, 4, 59, 0, [("r2", "r1"), "role"]),
    (cond, 4, 58, 1, [("copy of r2", "copy of r1"), arm, "hidden"]),
    (cond, 6, 22, 0, [mut, arm, "row"]),
    (cond, 6, 24, 1, [("mutable reference", "immutable reference"), pay, "role"]),
    (cond, 7, 83, 3, [("reference to b", "reference to a"), other, "column"]),
    (cond, 8, 56, 2, [("i == 0", "i != 0"), "hidden"]),
    (single, 3, 13, 0, [through, "column"]),
    (single, 3, 14, 1, [through, pay, "lane"]),
    ("downgraded_ref_into_holder_1570", 9, 16, 1, [("reference to *r5", "reference to r5"), "role"]),
])
