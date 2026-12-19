from svg_replays import run

plain = "cell_through_ref_1149"
short = "combos/bool_short_circuit_holds_refcell_temp_to_stmt_end"
branch = "combos/diverging_arm_drops_refcell_guard_while_surviving_path_mutates"
choose = "combos/ed2024_if_let_drops_refcell_before_else"
guard = "combos/guard_borrows_refcell_temporary"
shared = "combos/refcell_borrow_copy_extracts_value_releasing_guard"
opt = "combos/refcell_option_box_take_avoids_double_borrow"

run([
    (plain, 6, 20, 0, [("temporary", "named"), ("RefMut", "Ref"), "role", "destination"]),
    (plain, 6, 23, 0, [("guard mutably", "guard immutably"), "row"]),
    (plain, 6, 24, (2, [53]), [("*r.borrow_mut()", "*q.borrow_mut()"), ("push", "pop")], 53),
    (plain, 6, 25, 1, ["column", "hidden"]),
    (short, 4, 12, 0, [("guard immutably", "guard mutably"), ("is_empty", "push")]),
    (short, 4, 13, (2, [28]), [("*cell.borrow()", "*cell.borrow_mut()")], 28),
    (short, 4, 14, 1, ["row", "role"]),
    (short, 4, 47, 0, [("true", "false"), "lane"]),
    (branch, 4, 72, 0, [("false", "true"), "hidden"]),
    (branch, 4, 73, (1, [36]), [("reborrow", "copy", "reborrow", "copy")], 36),
    (choose, 4, 65, 0, [("None", "Some"), "role"]),
    (choose, 4, 67, 2, ["no-lane", "row"]),
    (guard, 4, 70, 0, [("len()", "size()"), "destination"]),
    (guard, 4, 75, 1, ["hidden", "lane"]),
    (shared, 6, 12, 0, [("clone", "clear"), "row"]),
    (shared, 6, 13, (2, [38]), [("clone", "clear")], 38),
    (opt, 4, 12, 0, [("take", "replace"), "hidden"]),
    (opt, 4, 13, (2, [56]), [("take", "replace")], 56),
])
