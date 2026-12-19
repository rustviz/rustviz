from svg_replays import run

loop = "loop_break_value_receivers"
conditional = "loop_break_value_cond_receivers"
pair = "wt1_destructuring_lets"
old = "destructuring_assign_loop_1253"
loss = ("can’t use", "can use", "Unusable", "Usable")
stage = ("temporary", "caller")
result = ("value moved from", "copy of")
first = ("first field", "second field")
second = ("second field", "first field")
replaced = ("requires mut on", "needs no mut for")
arm = ("c is true", "c is false")
test = ("n == 6", "n != 6")
run([
    (loop, 4, 16, 0, [loss, stage, "row"]),
    (loop, 4, 28, 3, [first, result, "hidden"]),
    (loop, 4, 19, 3, [first, ("from x", "from y"), "column"]),
    (loop, 4, 19, 6, [second, result, "role"]),
    (loop, 4, 30, 0, [stage, ("to b uses", "to a uses", "for b", "for a"), "hidden"]),
    (conditional, 4, 36, 0, [test, loss, "lane"]),
    (conditional, 4, 41, 2, [test, first, "role"]),
    (conditional, 4, 44, 3, [test, result, "row"]),
    (pair, 12, 7, 0, [arm, stage, "column"]),
    (pair, 12, 23, 2, [arm, ("first field of the first", "second field of the first"), "row"]),
    (pair, 12, 24, 3, [arm, ("a String", "a Vec"), "hidden"]),
    (pair, 12, 28, 2, [arm, second, "role"]),
    (old, 4, 8, 0, [loss, stage, "hidden"]),
    (old, 4, 16, 2, [replaced, result, ("drops the old", "keeps the old", "dropped", "kept"), "row"]),
    (old, 4, 17, 2, [("from u", "from x"), "column"]),
])
