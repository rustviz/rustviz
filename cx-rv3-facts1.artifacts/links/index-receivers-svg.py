from svg_replays import run

ref = "index_reborrow_through_ref"
loop = "fubatch1_loop_exit_lines"
conditional = "combos/nll_conditional_return_of_borrow_works_via_re_index"
# A dot can show a combined hover with the neighboring call. Change
# the contributing call for its wording and the cited dot for placement.
run([
    (ref, 4, 37, (0, [86]), [("*rv", "rv"), ("rv[0]", "rv[1]")], 86),
    (ref, 4, 37, 0, ["role", "hidden"]),
    (ref, 4, 56, (0, [87]), [("rv[0]", "rv[2]")], 87),
    (ref, 4, 56, 0, ["column", "row"]),
    (ref, 4, 58, (1, [87]), [("push", "clear"), ("reborrow", "copy")], 87),
    (ref, 4, 58, 1, ["lane"]),
    ("index_assign_through_ref", 4, 5, (0, [67]), [("*dst", "dst")], 67),
    ("index_assign_through_ref", 4, 5, 0, ["column", "row"]),
    ("known_bugs/1123_self_reslice", 3, 20, 0, [("slice[1..]", "slice[2..]"), "hidden"], 19),
    ("return_elem_reborrow", 7, 16, (0, [151]), [("w[n]", "w[m]")], 151),
    ("return_elem_reborrow", 7, 16, 0, ["role", "lane"]),
    (conditional, 3, 45, (0, [81]), [("v[pos]", "v[0]")], 81),
    (conditional, 3, 45, 0, ["no-lane", "column"]),
    (loop, 4, 23, (0, [151]), [("*words", "words")], 151),
    (loop, 4, 23, 0, ["lane", "hidden"]),
    (loop, 4, 26, 1, [("len", "clear")], 151),
    (loop, 4, 26, 1, ["row"]),
    (loop, 3, 26, (0, [146]), [("*words", "words"), ("words[i]", "words[j]")], 146),
    (loop, 3, 26, 0, ["role"]),
    ("element_write_in_arm", 3, 104, 1, [("else branch", "then branch")], 149),
    ("element_write_in_arm", 3, 104, 1, ["no-lane", "column"]),
    ("loop_var_name_reuse", 3, 19, 1, [("v[..2]", "v[..3]")], 303),
    ("loop_var_name_reuse", 3, 19, 1, ["row"]),
    ("nfix1_neon_p40_argument_owner", 4, 32, 1, [("push_str", "push")], 86),
    ("nfix1_neon_p40_argument_owner", 4, 32, 1, ["no-lane", "role"]),
    # Only the dot contributes the clone clause to this combined hover.
    ("crfix2_twophase_index", 3, 15, 1, [("clone", "take"), "hidden"]),
    ("crfix2_twophase_index", 3, 15, 1, ["hidden"], 8),
])
