"""Both identical copies in x * x require an independently reachable arrow."""
from svg_replays import run

a = "operator_result_destination_1351"
b = "operator_result_struct_fields"
c = "unary_operand_copies"
d = "testBorrow"
run([
    (a, 21, 34, 0, [("neg", "mul"), ("wave", "other"), "role", "column"]),
    (a, 21, 33, 1, [("Move", "Copy"), "source", "row"]),
    (b, 16, 3, 0, [("immutable", "mutable"), ("neg", "mul"), "row", "hidden"]),
    (b, 16, 7, 1, [("Copy", "Move"), "lane", "role"]),
    (b, 17, 70, 1, [("neg", "not"), "destination", "hidden"]),
    (c, 7, 7, 0, [("last direct", "first direct", "Last direct", "First direct"), "column", "hidden"]),
    (c, 7, 2, 1, [("neg", "mul"), "row", "role"]),
    (c, 11, 49, 0, [("wave", "other"), "role", "hidden"]),
    (c, 11, 52, 1, [("wave", "other"), "lane"]),
    (d, 3, 1, 1, [("mul", "neg"), "hidden", "role", "row"]),
    (d, 3, 3, 2, [("Copy", "Move"), "hidden", "role", "source"]),
    (d, 3, 9, 1, [("mul", "add"), "destination", "lane"]),
    (d, 3, 8, 2, [("x", "y"), "destination", "row"]),
    (d, 3, 4, 0, [("last direct", "first direct", "Last direct", "First direct"), "lane", "column"]),
])
