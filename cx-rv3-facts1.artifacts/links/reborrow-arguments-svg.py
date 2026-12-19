"""Both call and dot must report the borrow on the same argument."""
from svg_replays import run

a = "stored_ref_var_arg_960"
b = "stored_borrow_holder_moved_990"
c = "stored_borrow_end_in_arms_997"
d = "known_bugs/1664_stored_reference_slot"
e = "rv3_issues/1664_mut_ref_var_stored_via_binding"
f = "unwind_paths_1884"
g = "diverging_field_holder_1884"
run([
    (a, 5, 8, 0, [("*r", "*hold"), ("call needs", "call has"), "role", "lane"]),
    (a, 5, 9, 0, [("mutably", "immutably", "Mutable borrow", "Immutable borrow")]),
    (a, 5, 9, 1, ["column", "hidden"]),
    (b, 5, 1, 0, [("last direct", "first direct", "Last direct", "First direct")]),
    (b, 5, 1, 1, ["column", "row"]),
    (c, 5, 14, 0, [("mutable reference", "immutable reference", "mutable access", "immutable access"), "hidden"]),
    (d, 3, 16, 0, [("*slot", "*u")]),
    (d, 3, 16, 1, ["row", "role"]),
    (d, 3, 17, 0, [("direct use", "indirect use"), "hidden", "column"]),
    (e, 3, 21, 0, [("call borrows", "call moves", "borrow", "move")]),
    (e, 3, 21, 1, ["role", "lane"]),
    (e, 3, 1, 0, [("*slot", "slot"), "row"]),
    (f, 5, 3, 0, [("*slot", "*value"), "lane", "column"]),
    (f, 5, 11, 0, [("needs", "loses")]),
    (f, 5, 11, 1, ["role", "hidden"]),
    (f, 11, 15, 0, [("mutably", "immutably", "Mutable borrow", "Immutable borrow"), "row"]),
    (f, 11, 0, 0, [("*slot", "slot")]),
    (f, 11, 0, 1, ["role", "column"]),
    (g, 7, 16, 0, [("true", "false"), ("moved.r", "moved")]),
    (g, 7, 16, 1, ["role", "row"]),
    (g, 7, 0, 0, [("moved.r", "moved.s"), "lane", "hidden"]),
])
