from svg_replays import run

swap = "tuple_destructure_assign"
pair = "destructure_assign_parts_1412"
join = "p4_join_review"
stage = ("temporary", "different place")
copied = ("copies the value in", "moves the value in", "Copy from", "Move from")
received = ("receives a copy of", "loses a copy of", "Store a copy of", "Remove a copy of")
field = ("w.1", "w.0")
true = ("c is true", "c is false")
false = ("else branch", "then branch")
run([
    (swap, 4, 9, 0, [copied, stage, ("assignment to x", "assignment to z", "for x", "for z"), "role"]),
    (swap, 4, 11, 2, [("copy of x", "copy of z"), "column"]),
    (swap, 4, 13, 2, [("x receives", "z receives", "in x.", "in z."), "row"]),
    (swap, 4, 20, 1, [stage, "hidden"]),
    (pair, 17, 69, 0, [field, copied, "lane"]),
    (pair, 17, 81, 2, [field, received, "row"]),
    (pair, 17, 83, 1, [stage, "role"]),
    (join, 6, 16, 0, [stage, copied, "column"]),
    (join, 6, 21, 2, [("copy of other", "copy of a"), received, "hidden"]),
    (join, 6, 9, 0, [true, stage, "row"]),
    (join, 6, 18, 2, [false, true, ("copy of b", "copy of a"), "role"]),
    (join, 6, 24, 3, [false, stage, "hidden"]),
    (join, 6, 27, 5, [true, false, "column"]),
])
