"""Change the visible date of receipt, effect, binding or carrier."""
from svg_replays import run

run([
    ("clos1_body_local", 3, 3, 0, [("L9", "L6"), ("a closure", "a future"), "hidden", "column"]),
    ("clos1_capture_events", 3, 64, 0, [("consume holds", "x holds"), "row", "lane"]),
    ("closure_with_cond", 4, 6, 0, [("L16", "L18"), "role", "hidden"]),
    ("combos/closure_captures_field_by_mut_for_destr_assign", 7, 8, 0, [("L12", "L11"), "column"]),
    ("combos/closure_with_let_wild_field_does_not_capture", 6, 8, 0, [("a closure", "a value"), "lane"]),
    ("shapes/cr_p17_try_closure", 3, 0, 0, [("L7", "L8"), "hidden"]),
    ("approx_async_135", 7, 5, 0, [("a future", "a closure"), "row", "role"]),
    ("vec_closure_cleanup_1779", 16, 0, 0, [("a future", "a closure"), ("L43", "L41"), "hidden"]),
])
