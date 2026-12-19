"""Arrows to returned fields, whole losses and the explicit tuple explanation."""
from svg_replays import run

pair = "shapes/cr_p07_generic"
first = ("first field", "second field")
second = ("second field", "first field")
move = ("has moved", "was copied", "moved.", "copied.")
loss = ("can’t use", "can use", "Unusable", "Usable")
extra = ("This tuple isn’t Copy", "This tuple is Copy", "non-Copy type", "Copy type")
run([
    (pair, 3, 7, 0, [move, loss, "column", "hidden"]),
    (pair, 3, 12, 1, [first, ("Move from x", "Move from y"), "row", "source", "role"]),
    (pair, 3, 11, 3, [second, "lane", "hidden"]),
    ("combos/generic_mem_swap_vs_destr_assign_swap", 4, 41, 0, [loss, move, "hidden"]),
    ("combos/generic_struct_update_keeps_base_only_when_t_copy", 7, 10, 1, [first, "row"]),
    ("combos/nested_box_never_copy_even_for_copy_inner", 3, 9, 1, [second, "source"]),
    ("index_assign_through_ref", 4, 2, 0, [loss, move, "lane", "role"]),
    ("known_bugs/1686_pattern_else_lender", 3, 58, 0, [("matches None", "matches Some"), "hidden"]),
    ("assign_unmodelled_place", 8, 43, 0, [loss, move, "column"]),
    ("combos/partial_move_and_reinit_through_nested_box", 6, 5, 0, [move, "row"]),
    ("or_pattern_tuple_scrutinee_nested", 3, 10, 0, [move, extra, "hidden"]),
    ("tuple_scrutinee_part_columns", 7, 11, 0, [loss, extra, "role", "lane"]),
])
