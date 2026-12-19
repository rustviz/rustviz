"""Check the callable glyph and receiver in the rendered SVG, in both styles."""
from svg_replays import run


def receiver(name):
    return ("reference to " + name, "reference to other", name + " borrowed", "other borrowed")


mut = ("FnMut call", "Fn call")
shared = ("Fn call", "FnMut call")
kind = ("immutable", "mutable")
field = "shapes/cxrt1_p07_generic_closure_field"
generic = "closure_arg_ref_captures"
boxed = "boxed_closure_borrow_1104"
run([
    ("bkfix3_review", 24, 2, 0, [mut, receiver("f"), "hidden"]),
    ("bkfix3_review", 24, 5, (0, [248]), [("ends", "starts"), "row"], 248),
    ("rv3_capture_body_writes", 3, 5, 0, [mut, "column", "role"]),
    (generic, 5, 2, 0, [mut, receiver("f"), "row"]),
    (generic, 5, 5, 0, ["column", "hidden"]),
    (generic, 5, 13, 0, [mut, "lane"]),
    (boxed, 10, 19, 0, [shared, kind, receiver("g")]),
    (boxed, 10, 32, 0, ["role", "column"]),
    (boxed, 16, 13, 0, [receiver("k"), "lane"]),
    (boxed, 16, 16, 0, [kind, "hidden"]),
    ("boxed_closure_drop_1107", 8, 24, 0, [shared, "role"]),
    ("closure_field_call", 11, 12, 0, [("w.f", "w.g"), kind, "column"]),
    ("closure_mutex_795", 4, 4, 0, [("*f", "f"), "row"]),
    ("closure_mutex_795", 4, 9, 0, [kind, "hidden"]),
    ("closure_return_move", 9, 6, 0, [receiver("a"), shared]),
    ("closure_return_move", 9, 60, 0, [receiver("m"), "lane"]),
    ("combos/closure_captures_rc_clone_to_outlive_original", 8, 19, 0, [mut, "hidden"]),
    ("combos/generic_fn_once_vs_fn_mut_closure_dispatch", 3, 12, 0, [shared, "row"]),
    ("combos/reborrowing_fnmut_closure_via_mut_ref_in_loop", 3, 5, 0, [mut, "column"]),
    (field, 6, 8, 0, [("task.run", "task.other"), ("requires mut on task", "requires mut on run")]),
    (field, 6, 17, 0, ["lane", "hidden"]),
    (field, 6, 32, 0, [("mutable", "immutable"), "role"]),
    ("shapes/v13b_f17_fnmut_counter", 3, 25, 0, [mut, ("each pass", "exit")]),
])
