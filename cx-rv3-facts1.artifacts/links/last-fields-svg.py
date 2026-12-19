from svg_replays import run

pair = "fields_maybe_all_moved_1583"
flag = "remaining_field_reaches_its_arm_move_1966"
triple = "struct_last_field_moved_in_arms_1541"
loop = "loop_drop_flags_1026"
nested = "loop_struct_line_1031"
move = ("move from", "copy from")
drop = ("to drop", "to keep")
all_out = ("all fields moved", "some fields moved")
empty = ("nor any", "or one", "No value", "One value")
arm = ("c is true", "c is false")
both = ("c is false and d is true", "c is true and d is false")
test = ("n == 0", "n != 0")
run([
    (pair, 8, 9, 0, [move, drop, ("w.a", "w.b"), "source"]),
    (pair, 8, 8, 1, [arm, move, ("w.a", "w.b"), "column"]),
    (pair, 8, 11, 2, [arm, empty, "lane"]),
    (pair, 8, 17, 0, [both, drop, "row"]),
    (pair, 8, 19, 2, [both, all_out, "hidden"]),
    (pair, 12, 13, 1, [("else branch", "first arm"), move, "role"]),
    (flag, 6, 17, 0, [("pair.right", "pair.left"), drop, "hidden"]),
    (flag, 6, 18, 2, [("flag is true", "flag is false"), all_out, "column"]),
    (triple, 12, 12, 1, [("t.c", "t.b"), drop, "row"]),
    (triple, 12, 14, 2, [arm, empty, "lane"]),
    (loop, 8, 27, 0, [test, move, "role"]),
    (loop, 8, 28, 1, [test, ("x.name", "x.tag"), "lane"]),
    (nested, 13, 45, 2, [test, all_out, empty, "hidden"]),
])
