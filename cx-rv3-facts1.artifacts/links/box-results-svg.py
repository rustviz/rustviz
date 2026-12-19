"""Completely moved Box, nonzero allocation and size-neutral state."""
from svg_replays import run

zst = "box_zst_drop_1608"
out = "box_contents_returned_1191"
alloc = ("it still owns its allocation", "you still own the Box",
         "Allocation still owned", "You still own the Box")
neutral = ("you still own the Box", "it still owns its allocation",
           "You still own the Box", "Allocation still owned")
loss = ("can’t read", "can read", "No whole use", "Whole use")
run([
    (zst, 7, 8, 0, [("c is true", "c is false"), "hidden", "row"]),
    (zst, 7, 8, 3, [neutral, "no-lane"]),
    (zst, 8, 4, 1, [loss, neutral, "hidden", "source"]),
    (zst, 8, 4, 2, [("*old", "old"), "source", "column"]),
    (zst, 9, 9, 0, [("to drop", "to take"), "role"]),
    (zst, 9, 11, 2, [neutral, "lane"]),
    ("rv3_owner_lines_1852", 16, 4, 1, [neutral, "row"]),
    ("box_contents_move", 6, 7, 1, [alloc, loss, "hidden"]),
    ("box_plain_contents_scope_end_929", 6, 19, 2, [alloc, loss, "no-lane"]),
    ("combos/expr_eval_panic_unwind_drops_sibling", 11, 8, 1, [alloc, "row"]),
    ("combos/slice_pat_through_box_array_partial_move", 3, 6, 0, ["hidden", "source"]),
    (out, 3, 2, 2, [("caller", "callee"), "hidden"]),
    (out, 6, 1, 0, [("the String in", "the tuple in"), "source"]),
    (out, 7, 4, 0, [("first field", "second field"), "hidden"]),
    (out, 7, 3, 2, [("second field", "first field"), "row"]),
    (out, 9, 4, 1, [alloc, "lane"]),
    (out, 11, 3, 0, [("element 0", "element 1"), "role"]),
])
