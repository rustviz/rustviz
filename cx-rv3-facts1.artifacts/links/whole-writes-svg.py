from svg_replays import run

first = "arm_join_boundaries_1966"
loop = "loop_break_value_receivers"
conditional = "loop_break_reassign_drop"
owner = "edition2024/chain_assign_then_move_603"
box = "edition2024/if_let_chain_box_write"
ref = "edition2024/if_let_chain_deref_write"
field = "edition2024/if_let_chain_field_write"
arm = ("flag is true", "flag is false")
loss = ("can’t use", "can use", "Unusable", "Usable")
move = ("value moved from", "copy of")
old = ("drops the old", "keeps the old", "dropped", "kept")
test = ("matches Some", "matches None")
direct = ("from a to", "from a through")
write = ("writes a new value", "reads a value", "is written", "is read")
via = ("through r", "through v")
run([
    (first, 15, 15, 0, [arm, loss, "lane"]),
    (first, 15, 21, 1, [arm, move, "role"]),
    (loop, 4, 3, 0, [loss, "column"]),
    (loop, 4, 8, 1, [move, old, "row"]),
    (conditional, 3, 60, 1, [("i == 3", "i != 3"), move, "hidden"]),
    (conditional, 4, 60, 1, [("is false", "is true"), ("requires mut", "no mut"), "column"]),
    (owner, 4, 10, 0, [test, loss, "row"]),
    (owner, 4, 9, 1, [test, direct, "destination"]),
    (owner, 4, 12, 2, [test, move, "lane"]),
    (box, 3, 15, 1, [test, ("*b", "b"), "source"]),
    (box, 3, 14, 2, [test, write, "row"]),
    (ref, 3, 12, 1, [direct, ("*r", "r"), "hidden"]),
    (ref, 3, 14, 2, [write, "role"]),
    (ref, 3, 15, 3, [test, via, "column"]),
    (field, 5, 14, 0, [loss, test, "hidden"]),
    (field, 5, 19, 1, [("r.name", "r.tag"), direct, "row"]),
    (field, 5, 17, 2, [test, write, "lane"]),
    (field, 5, 18, 3, [("p.name", "p.tag"), via, "row"]),
])
