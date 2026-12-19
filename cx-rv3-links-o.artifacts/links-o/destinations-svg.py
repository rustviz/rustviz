"""Alter individual places and sibling end clauses on real lender dots."""
from svg_replays import run

run([
    ("alias_d_capture", 8, 119, 0, [("for h.r", "for h.n"), ("created for x", "created for y"),
                                    "hidden", "role", "lane", "column", "row"]),
    ("borrow_struct_overwrite_whole", 16, 99, 0, [("p.b", "p.a"), ("p.a", "p.b"), "column", "hidden"]),
    ("known_bugs/1588_field_repoint_in_arm", 8, 41, 0,
     [("for h.r", "for h.q"), ("borrow of t ends", "borrow of t starts"), "no-lane", "lane", "row"]),
    ("iter_mut_holder_1399", 6, 591, 0, [("*e3", "*el"), ("*e5", "*e7"), "row", "hidden"]),
    ("crfix2_slice_from_end", 5, 32, 0, [("dereferencing", "formatting"),
                                        ("when ends returns", "when tail2 returns",
                                         "on return from ends", "on return from tail2"), "hidden", "column"]),
    ("field_lenders_1354", 8, 186, 0, [("dereferencing", "formatting"), "row", "role"]),
    ("edition2024/rv3_1969_00016", 19, 384, 0,
     [("a in longest", "b in longest"), ("take_gen", "longest"), "hidden", "lane", "column"]),
    ("param_ref_binding_own", 12, 52, 0, [("argument 1", "argument 2"), "row", "hidden"]),
    ("return_shared_ref", 6, 113, 0, [("for formatting", "for input"), ("in pick", "in first_word"), "hidden"]),
])
