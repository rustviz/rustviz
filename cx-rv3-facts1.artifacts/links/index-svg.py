from svg_replays import run

# The call and dot can present a combined hover. Change the actual
# contributing node, or both when the same sentence occurs twice.
run([
    ("index_assign", 5, 35, (0, [107]), [("v[0]", "v[2]")], 107),
    ("index_assign", 5, 43, (0, [107]), [("v[2]", "v[0]")], 107),
    ("index_assign", 5, 45, (1, [52]), [("an element of v", "an element of w")]),
    ("index_assign", 5, 45, 1, ["hidden", "column", "role", "lane", "row"], 107),
    ("element_write_in_arm", 3, 36, (0, [145]), [("else branch", "then branch")], 145),
    ("borrow_elem_vec_of_refs_894", 4, 23, 0, [("names[i]", "names[j]"), ("for e", "for r")], 67),
    ("borrow_elem_vec_of_refs_894", 4, 23, 1, [("indexing names", "indexing other"),
                                               "hidden", "lane", "row", "role"]),
    ("get_mut_param_967", 4, 5, 1, [("mutable reference into w", "immutable reference into w")]),
    ("approx_element_ref_689", 3, 36, 1, [("*slots[0]", "slots[0]"), "column", "hidden"]),
])
