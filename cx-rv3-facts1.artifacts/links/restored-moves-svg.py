"""Damage the state before, during or after the subsequent store."""
from svg_replays import run

a = "known_bugs/1645_move_then_two_reassigns"
b = "straight_display_windows_1966"
c = "rv3_1916_drop_holder_one_line"
run([
    (a, 3, 2, 0, [("moved into drop", "moved into keep"), "column", "lane"]),
    (a, 3, 1, 2, [("first reassignment", "second reassignment"),
                  ("second reassignment", "third reassignment"), "row", "hidden"]),
    (a, 3, 4, 1, [("to drop", "to keep"), "source", "row"]),
    (b, 6, 1, 2, [("String::new", "String::from"), ("requires mut", "needs no mut"), "column"]),
    (b, 6, 2, 0, [("this assignment", "another assignment"), "role", "hidden"]),
    (b, 6, 4, 1, [("to consume", "to drop"), "source", "role"]),
    (c, 9, 25, 2, [("holds a H", "holds a G"), "column", "row"]),
    (c, 9, 26, 0, [("else branch", "if branch"), "hidden", "lane"]),
    (c, 9, 28, 1, [("else branch", "if branch"), ("to drop", "to keep"), "source", "role"]),
])
