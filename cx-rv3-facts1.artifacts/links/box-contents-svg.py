from svg_replays import run

straight = "box_contents_move_string"
maybe = "box_contents_maybe_moved_join_921"
tuple_box = "box_payload_whole_move_898"
call = "box_reboxed_after_deref_move_1145"
loss = ("can’t read", "can read", "No whole use", "Whole use")
removed = ("were moved out", "were copied")
name = ("*b", "b")
branch = ("else branch", "if branch")
run([
    (straight, 3, 4, 0, [name, ("to s.", "to t."), "source", "destination", "hidden"]),
    (straight, 3, 4, 1, [loss, removed, ("allocation", "value", "Allocation", "Value"), "source", "hidden"]),
    (straight, 3, 4, 2, [name, ("moved", "copied"), "column", "role"]),
    (maybe, 6, 32, 0, [("k == 1", "k == 0"), ("*f", "*g"), "lane"]),
    (maybe, 6, 32, 1, [removed, "lane"]),
    (maybe, 6, 32, 2, [loss, "row"]),
    (maybe, 6, 32, 3, [("k == 1", "k == 0"), ("*f", "*g"), "hidden"]),
    (call, 5, 4, 0, [("_s in take", "_t in take"), name, "source"]),
    (call, 5, 4, 1, [removed, loss, "row"]),
    (tuple_box, 4, 347, 0, [branch, ("*b4", "*b3"), ("_p in take", "_t in take"), "role"]),
    (tuple_box, 4, 347, 3, [loss, "source"]),
    (tuple_box, 4, 242, 5, [branch, ("tuple", "String"), ("*b3", "*b4"), "hidden"]),
    ("rv3_issues/1814_drop_deref_box", 3, 6, 0, [("to drop", "to take"), name, "role"]),
])
