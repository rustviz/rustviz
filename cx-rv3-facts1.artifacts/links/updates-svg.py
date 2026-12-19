from svg_replays import run

juggle = "shapes/v13b_f03_option_mut_juggle"
run([
    ("box_deref_assign", 3, 6, 0, [("*b", "b"), "role", "row", "hidden", "lane"]),
    ("box_deref_reborrow_holders", 11, 13, 0, [("q.1", "q.0"), "column"]),
    ("known_bugs/1689_kept_field_loans", 78, 14, 0, [("inner.0", "outer.0"), "row"]),
    ("rv3_facts_review_1833", 14, 26, 0, [("h.r", "h.n"), "hidden"]),
    ("cursor_as_mut_main_2023", 6, 43, 0, [("n.val", "n.next"), ("On each pass", "After the loop")]),
    ("field_through_box_2025", 10, 8, 0, [("mutable reference", "immutable reference"), "column"]),
    ("shapes/v13_s20_split_at_mut", 3, 57, 0, [("*left", "*right"), "hidden", "role", "lane"]),
    (juggle, 3, 32, 0, [("**r", "*r"), ("Some arm", "None arm"), "column"]),
    (juggle, 3, 91, 0, [("mutable reference r", "mutable reference x")]),
    ("p4_arm_review", 8, 78, 0, [("mutable reference r", "mutable reference s"), "row"]),
    # The call and dot share a hover but contribute different clauses.
    ("index_assign", 5, 21, (0, [106]), [("v[1]", "v[2]")], 106),
    ("index_assign", 5, 21, 1, [("element of v", "element of u"), "lane"]),
    ("compound_assign", 6, 19, 1, [("element of *v", "element of v"), "hidden", "role"]),
    ("combos/two_phase_compound_assign_index_in_loop", 3, 76, (0, [23]), [("nums[i]", "nums[j]")], 23),
    ("element_write_in_arm", 3, 31, (0, [144]), [("When c is true", "When c is false")], 144),
    ("element_write_in_arm", 3, 31, 1, ["column", "lane", "no-lane", "row"]),
])
