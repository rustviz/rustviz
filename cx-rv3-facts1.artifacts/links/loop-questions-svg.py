"""Mutate the iterator receipt, connecting segment and ? copy in actual panels."""
from svg_replays import run

cases = []
for f, put, name in [("intj_d33_pass_guard", 32, "o"), ("try_block_drops_1656", 52, "item")]:
    cases.extend([
        (f, 6, put, 0, [("next Option", "last Option"), ("each pass", "exit"), "column", "role"]),
        (f, 6, put+1, 1, [("owns its Option", "owns a String"), ("Copy", "Send"), "row", "hidden"]),
        (f, 6, put, 2, [("in "+name+".", "in x.", "from "+name+".", "from x."), "role", "column"]),
        (f, 6, put+1, 3, [("? operator", "next function"), "row", "lane"]),
        (f, 6, put, 4, [("succeeds", "fails"), ("success value", "residual"), "row", "hidden"]),
    ])
run(cases)
