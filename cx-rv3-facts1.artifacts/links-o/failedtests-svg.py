"""Exercise the pointer over the implicit alternative independently in both styles."""
from svg_replays import run

both = "edition2024/progen_1906_2711_38_event_on_dead_column"
change = ("false", "true")
slice_test = ("slice is empty", "slice is nonempty")
none = ("matches None", "matches Some")
effect = (" ends", " starts")
wrong = ("borrow of ", "borrow of another ")
run([
    ("borrow_struct_moved_holder", 22, 24, 0, [change, ("w.len()", "z.len()"), effect, "row", "lane", "no-lane", "column", "role", "hidden"]),
    ("else_if_holder_copy_1421", 8, 32, 0, [("u.len()", "r.len()"), ("u.is_empty()", "r.is_empty()"), effect, "lane", "column"]),
    ("write_after_reborrow_1516", 8, 20, 0, [change, effect, wrong, "lane", "row"]),
    (both, 5, 27, 0, [slice_test, ("L5", "L6"), effect, "lane", "no-lane", "row", "column"]),
    (both, 5, 28, 0, [slice_test, wrong, "role", "lane", "hidden"]),
    (both, 5, 43, 0, [change, ("nonempty", "empty"), effect, "row", "lane", "no-lane"]),
    ("fubatch2_if_false_skipped_path", 3, 5, 0, [change, ("created for r", "created for other"), effect, "lane", "row"]),
    ("rv3_v2_iterator_contents", 4, 244, 0, [none, wrong, "lane", "column"]),
    ("shapes/v13b_f15_get_mut_maybe_move", 4, 40, 0, [none, ("mutable", "immutable"), effect, "row", "role", "hidden"]),
    ("vfix6_stored_reference_alternatives", 5, 32, 0, [none, effect, "lane", "no-lane"]),
])
