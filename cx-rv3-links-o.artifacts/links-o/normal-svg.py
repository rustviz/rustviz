"""Distinguish the normal close from residual and explicit returns."""
from svg_replays import run

A = "edition2024/rv3_1969_00108"
B = "edition2024/rv3_1907_shared_row_reservation"
C = "edition2024/progen_1906_1127_01_copied_parameter"
run([
    (A, 9, 267, 0, [("dropped", "kept"), ("s goes", "v goes"), "column", "row", "hidden", "lane"]),
    (A, 9, 308, 0, [("scope", "loop"), "role", "hidden"]),
    (A, 9, 268, 0, [("scope", "loop"), "row", "hidden"]),
    (B, 9, 358, 0, [("a drop flag and drops", "a flag and moves", "if initialized", "unconditionally"),
                    "row", "hidden", "lane", "column"]),
    (B, 9, 359, 0, [("scope", "loop"), "lane", "row"]),
    (C, 6, 482, 0, [("variant", "value"), ("String", "number"), "role", "column", "lane"]),
    (C, 6, 521, 0, [("flag is set", "flag is clear"), "hidden", "row"]),
    ("rv3_1935_27", 4, 72, 0, [("String", "Option"), "hidden", "row", "column"]),
])
