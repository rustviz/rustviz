"""Check both contributors to the combined hover and the transfer itself."""
from svg_replays import run

f = "known_bugs/1595_struct_arm_parts_moved"
run([
    (f, 61, 4, 0, [("to p in", "to q in"), "column", "row", "hidden"]),
    (f, 61, 10, 1, [("immutable", "mutable"), "source", "role"]),
    (f, 61, 156, 0, [("moves to", "copies to", "Move from", "Copy from"), "row", "column"]),
    (f, 61, 319, 0, [("result of mk", "result of g", "mk’s result", "g’s result"), "role", "lane"]),
])
