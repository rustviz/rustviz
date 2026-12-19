"""Mutate the numbered operands, their receiver or the iterable itself."""
from svg_replays import run

zip_call = "chain_writes_1082"
moving = "mut_ref_moved_into_loop_1365"
adapter = "ref_into_adapter_1076"
field = "field_borrow_through_ref_1073"
item = "rv3_iterator_item_1972"
run([
    (zip_call, 4, 15, 0, [("argument 1", "argument 2"), "source", "row"]),
    (zip_call, 4, 31, 1, [("argument 2", "argument 1"), "lane", "hidden"]),
    (zip_call, 4, 38, 2, [("for loop", "next call"), "column"]),
    (zip_call, 5, 14, 0, [("iter_mut", "iter"), "hidden"]),
    (moving, 3, 23, 1, [("in b to zip", "in a to zip", "from b to zip", "from a to zip"), "destination"]),
    (moving, 3, 14, 2, [("for loop", "other call"), "source"]),
    (moving, 5, 24, 0, [("to chain", "to zip"), "column", "row"]),
    (moving, 6, 26, 0, [("iter_mut", "iter"), "role"]),
    (adapter, 3, 14, 1, [("Copy from", "Move from"), "source", "hidden"]),
    (adapter, 4, 23, 2, [("zip", "chain"), "lane"]),
    (adapter, 5, 31, 1, [("to chain", "to zip"), "role"]),
    (adapter, 6, 94, 0, [("iter", "iter_mut"), "destination"]),
    (field, 7, 12, 0, [("iter_mut", "iter"), "column", "lane"]),
    (field, 8, 24, 0, [("iterable", "receiver"), "source"]),
    ("for_element_move_forms", 4, 18, 0, [("more", "other"), "source"]),
    ("for_element_move_forms", 4, 158, 0, [("drain", "iter"), "row"]),
    ("for_ref_holder_1389", 3, 329, 1, [("both iterators", "neither iterator"), "hidden"]),
    (item, 4, 124, 0, [("On each pass", "After the loop"), "role"]),
    (item, 4, 225, 0, [("runs out of items", "breaks"), "hidden"]),
    ("rv3_review_value_arguments", 15, 8, 1, [("ignore", "other"), "source"]),
    ("closure_field_capture_through_ref_1093", 12, 27, 0, [("map", "filter"), "column"]),
    ("p4_iterator_review", 13, 70, 0, [("produce", "take"), "lane"]),
    ("combos/labeled_loop_break_drops_inner_refcell_guard_before_outer_mut", 4, 71, 0,
     [("On each pass", "After the loop"), "row"]),
])
