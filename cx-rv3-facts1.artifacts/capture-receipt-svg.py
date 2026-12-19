"""The argument receipt must also disappear from the final ledger."""
from links.svg_replays import run

run([
    ("clos1_capture_events", 5, 8, 0, [("move from", "copy from"), ("Inside the closure, ", ""),
                                      "row", "hidden", "lane", "column", "role"]),
    ("clos1_capture_events", 5, 7, 0, [("to drop.", "to len.")]),
    ("clos1_capture_events", 5, 10, 0, [("the captured v", "the captured a")]),
    ("closure_arg_move_captures", 11, 4, 0, [("to drop.", "to the return value.")]),
    ("closure_whole_struct_capture", 8, 1, 0, [("x in show", "y in show"), ("x in show", "show")]),
    ("shapes/v13_s45_closure_returns_local", 4, 7, 0, [("copy from", "move from")]),
    ("shadow_closure_fate", 4, 2, 0, [("captured u₂", "captured u")]),
])
