from svg_replays import run

it = "for_over_iterator_var"
heads = "for_head_moved_1129_1164"
pair = "two_field_borrow_through_ref_1080"
loss = ("can’t use", "can use", "Unusable", "Usable")
move = ("has moved", "was copied", "moved.", "copied.")
run([
    (it, 3, 24, 0, [loss, move, "row"]),
    (it, 3, 25, 0, [("it’s value", "a value", "it moved", "it2 moved"), "column"]),
    (it, 3, 99, 0, [loss, move, "hidden"]),
    (heads, 11, 11, 0, [move, loss, "role"]),
    (heads, 12, 2, 0, [("r2’s value", "r3’s value", "r2 moved", "r3 moved"), loss, "column"]),
    (heads, 13, 30, 0, [move, loss, "hidden"]),
    ("rv3_v2_iterator_contents", 7, 3, 0, [move, loss, "lane"]),
    ("shapes/v13_s15_deref_coercion_slice_mut", 3, 2, 0, [loss, move, "role"]),
    (pair, 18, 61, 0, [loss, "hidden"]),
    (pair, 18, 62, 0, [move, "row"]),
])
