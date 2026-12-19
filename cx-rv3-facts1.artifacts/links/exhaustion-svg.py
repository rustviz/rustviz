"""CP54. The specific iterator in the caption must match both panels."""
from svg_replays import run

run([
    ("breakless_loop_return_1041", 4, 25, 0,
     [("loop on L20", "loop on L19"), ("loop on L20", "loop"), "hidden", "row"]),
    ("combos/labeled_loop_borrow_released_on_break_outer", 3, 122, 0,
     [("loop on L6", "loop on L4"), ("runs out of items", "takes another item"), "column", "hidden"]),
    ("combos/labeled_loop_break_drops_inner_refcell_guard_before_outer_mut", 4, 100, 0,
     [("loop on L8", "loop on L6"), ("loop on L8", "inner loop"), "role", "lane"]),
    ("n2_note_lanes", 6, 24, 0, [("loop on L44", "loop on L43"), ("borrow of v", "borrow of w"), "row", "hidden"]),
])
