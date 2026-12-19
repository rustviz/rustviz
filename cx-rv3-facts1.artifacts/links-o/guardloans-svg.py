"""Damage the linked guard arrow separately from either lifetime dot."""
from svg_replays import run

both = "combos/bool_short_circuit_holds_refcell_temp_to_stmt_end"
deref = "refcell_deref_assign_move"
run([
    ("cell_through_ref_1149", 6, 22, 0, [("push", "pop"), ("mutably", "immutably"), "row", "role", "hidden", "lane"]),
    ("cell_through_ref_1149", 6, 31, 0, [("RefMut", "Ref"), ("ends", "continues"), "role", "hidden"]),
    (both, 4, 23, 0, [("is_empty", "clear"), ("immutably", "mutably"), "lane", "role"]),
    (both, 4, 55, 0, [("true", "false"), ("RefMut", "Ref"), "row", "hidden"]),
    ("combos/guard_borrows_refcell_temporary", 4, 27, 0, [("Some", "None"), "hidden", "lane"]),
    ("combos/closure_in_ed2024_if_let_else_after_refcell_temp_drop", 5, 20, 0, [("push", "pop"), "hidden", "lane"]),
    (deref, 4, 20, 0, [("after the write", "before the write"), ("RefMut", "Ref"), "row", "hidden", "lane"]),
    ("shapes/v13_s13_rc_refcell_two_owners", 5, 20, 0, [("RefMut", "Ref"), "row", "role"]),
    ("combos/rc_refcell_list_pop_via_mem_replace", 13, 128, 0, [("Cons", "Other"), "hidden", "lane"]),
    ("approx_runtime_borrow_685", 10, 37, 0, [("ends", "begins"), "row", "role", "column", "hidden"]),
    ("approx_runtime_borrow_685", 10, 37, 1, [("Ref", "RefMut"), "row", "role", "hidden", "lane"]),
    ("bkfix3_review", 10, 141, 0, [("shared", "other"), "column", "lane"]),
    (deref, 4, 27, 0, [("RefMut", "Ref"), "hidden", "lane", "column"]),
    (deref, 4, 27, 1, [("RefMut", "Ref"), "row", "role", "lane"]),
    ("combos/let_wild_drops_refmut_immediately_unlike_named", 4, 10, 0, [("cell", "other"), "hidden", "column"]),
])
