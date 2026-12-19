from svg_replays import run

literal = "plain_literal_moves_1301"
value = "value_not_resource_1163"
node = "combos/bst_rotate_reinit_moved_child"
loss = ("can’t use", "can use", "Unusable", "Usable")
move = ("moved", "copied")
typed = ("isn’t Copy", "is Copy", "has a non-Copy type", "has a Copy type")
run([
    (literal, 7, 1, 0, [move, loss, "hidden"]),
    (literal, 7, 2, 1, [typed, ("p’s value", "p’s resource", "p moved", "q moved"), "role"]),
    (literal, 8, 1, 0, [loss, typed, "row"]),
    (literal, 9, 2, 0, [move, loss, "column"]),
    (value, 15, 4, 0, [loss, typed, "role"]),
    (value, 17, 6, 0, [typed, move, "hidden"]),
    (value, 17, 11, 0, [loss, move, "row"]),
    ("struct_literal_moves_1173", 12, 13, 0, [move, loss, "column"]),
    ("ctor_let_950", 12, 5, 0, [move, ("b’s resource", "a’s resource", "b moved", "a moved"), "role"]),
    ("tuple_scrutinee_nested", 3, 7, 0, [loss, move, "hidden"]),
    ("enum_payload_destructure_temp", 6, 8, 0, [typed, loss, "row"]),
    (node, 13, 26, 0, [("matching Node then Some", "matching Node then None"), move, "lane"]),
    (node, 13, 25, 0, [("until you assign", "before you assign", "until reassigned", "after reassignment"), "column"]),
])
