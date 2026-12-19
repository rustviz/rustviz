"""Change the actual carrier of the receipt, then its coincident dot."""
from svg_replays import run

action = ("borrow of", "copy of")
mut = ("a mutable", "an immutable", "Mutable", "Immutable")
shared = ("an immutable", "a mutable", "Immutable", "Mutable")
rr = "repoint_review"
cases = []
for prog, k, i, glyph, changes in [
    ("borrow_struct_overwrite_call", 22, 12, 264, [("*hold.r", "hold.r"), ("r in make", "s in make")]),
    (rr, 13, 55, 517, [("h.sibling", "h.r"), ("value in read", "v in read"), action]),
    (rr, 17, 40, 545, [("*h.r", "*h.sibling"), shared]),
    ("double_deref_receiver_952", 12, 1, 159, [("**d", "*d"), ("p in plain", "p in other"), action]),
    ("method_arg_unnamed_receiver", 8, 14, 48, [("reborrow", "borrow"), ("t in add", "s in add")]),
    ("rv3_issues/1732_receiver_store_two_args", 11, 16, 79, [("y in store", "x in store"), shared]),
    ("closure_value_not_resource", 6, 25, 75, [("pr", "pf"), ("f in apply", "g in apply")]),
    ("generic_by_value_ref", 5, 1, 36, [("x in id", "x in other"), action]),
    ("edition2024/rv3_1969_00000", 10, 3, 26, [("_t in take_gen", "t in take_gen"), mut]),
    ("repoint_occurrences", 4, 23, 93, [("reborrow", "borrow"), ("*r", "*s")]),
    ("repoint_occurrences", 4, 46, 93, [("value in read", "v in read"), shared]),
    (rr, 6, 43, 443, [("*r", "r"), action]),
    (rr, 9, 66, 451, [("v in inspect", "v in read"), ("*r", "*s")]),
    (rr, 23, 25, 460, [("reborrow", "borrow"), ("*r", "*s")]),
]:
    cases.append((prog, k, i, (0, [glyph]), changes + ["column", "source"], glyph))
    cases.append((prog, k, i, 0, ["lane", "role", "row", "hidden"]))
run(cases)
