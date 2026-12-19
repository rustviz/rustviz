"""Re-dispatch the jump caption in the browser after changing field and branch identities."""
from svg_replays import run

drop = ("Rust drops", "Rust keeps")
move = ("was moved out", "was copied")
guard = ("When c is true", "When c is false")
run([
    ("block_break_local_1288", 7, 13, 0, [guard, ("g.bio", "g.name"), "lane", "row", "hidden"]),
    ("block_break_local_1288", 8, 26, 0, [("t.1", "t.0"), move, "role", "column", "lane"]),
    ("break_field_out_1280", 12, 13, 0, [guard, move, "row", "role", "hidden"]),
    ("break_field_out_1280", 14, 24, 0, [drop, ("t.0 was", "t.1 was"), "column", "lane"]),
    ("break_field_out_1280", 15, 33, 0, [("o.inner.tag", "o.inner.first"), move, "role", "hidden"]),
    ("break_field_out_1280", 15, 35, 0, [("o.inner.tag and o.note", "o.note and o.inner.tag"), guard, "row"]),
    ("break_field_out_1280", 16, 13, 0, [("When 0 matches", "When 1 matches"), drop, "lane", "hidden"]),
    ("break_field_out_1280", 18, 40, 0, [guard, ("q.bio", "q.name"), "column", "row"]),
    ("break_field_out_1280", 19, 20, 0, [drop, move, "role", "lane"]),
    ("early_return_field_1141", 19, 32, 0, [("l.bio.len()", "l.name.len()"), move, "column", "hidden"]),
])
