"""Edit the physical mark carrying each Deref input clause."""
from svg_replays import run

move = ("borrows", "moves", "borrow of", "move of")
kind = ("immutably", "mutably", "Immutable", "Mutable")
purpose = ("to dereference", "to copy", "for dereferencing", "for copying")
branch = "manually_drop_maybe_moved_1147"
field = "shapes/cxrt1_p28_ref_map"
loop = "combos/continue_releases_refmut_guard_before_next_iter_borrow"
pair = "struct_from_call_unread_field_1355"
items = [
    ("manually_drop_local", 8, 80, 0, [("h.a", "h.b"), move, "role", "column", "row"]),
    (branch, 16, 9, 0, [("When c is true", "When c is false"), ("*mi", "*mo"), "hidden", "lane"]),
    (branch, 17, 30, 0, [("On each pass", "On the last pass"), move, "column", "lane", "source"]),
    ("p4_note_review", 12, 17, 0, [("for *guard", "for *another"), move, "hidden", "row"]),
    ("rc_inside_flag", 4, 33, 0, [("for *a", "for *b"), kind, "lane", "role"]),
    ("p4_result_loans", 6, 1, 0, [("*s", "*r"), purpose, "row", "column"]),
    ("shapes/cxrt1_f4_guard_reference", 6, 2, (0, [22]), [("*writable", "*other"), purpose, "column"], 22),
    ("shapes/cxrt1_f4_guard_reference", 6, 2, 0, ["row", "lane", "hidden"]),
    (field, 6, 61, 0, [kind, purpose, "hidden", "role"]),
    ("combos/break_value_drops_refcell_guard_before_outer_borrow_mut", 4, 13, 0,
     [purpose, move, "lane", "column"]),
    (loop, 4, 74, 0, [("comparison is false", "comparison is true"), purpose, "role", "row"]),
    (loop, 4, 53, 0, [("comparison is true", "comparison is false"), ("push", "pop"), "role", "column"]),
    ("get_mut_write_861", 6, 296, 0, [("b.items", "b.name"), ("get_mut", "get"), "row", "hidden"]),
    ("shapes/v13b_f19_retain_sort_closure", 3, 32, 0, [("sort_by_key", "sort"), move, "lane", "row"]),
]
# A single viewer hover can combine the circle and the call symbol.
# Alter their contributions separately, keeping both anchors reachable.
for program, body, event, glyph, changes in [
    ("borrow_through_aggregate_1340", 47, 55, 407, [("*s5", "*s4"), purpose]),
    (field, 6, 46, 54, [("writable", "other"), purpose]),
    (pair, 15, 1, 91, [("c in two", "d in two"), ("d in two", "c in two"), purpose]),
    (pair, 16, 21, 93, [("c in pair", "d in pair"), ("d in pair", "e in pair"), ("*s1", "*s2")]),
]:
    items.append((program, body, event, (0, [glyph]), changes + ["source", "column"], glyph))
    items.append((program, body, event, 0, ["role", "lane", "hidden", "row"]))
run(items)
