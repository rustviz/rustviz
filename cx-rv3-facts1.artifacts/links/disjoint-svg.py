from svg_replays import run

fields = "closure_disjoint_field_capture"
bag = "closure_field_capture_through_ref_1093"
pair = "combos/closure_body_matches_captured_enum_with_or_pat"
two = "rv3_issues/1758_closure_two_field_captures"
run([
    (fields, 6, 8, 0, [("p.name", "p.nick"), "source", "destination", "row", "lane", "hidden", "role"]),
    (fields, 6, 8, 1, [("p.name", "p.nick"), "column", "hidden"]),
    (fields, 6, 88, 0, [("q.nick", "q.name"), "source", "role", "row"]),
    ("closure_tuple_element_capture", 3, 8, 0, [("t.0", "t.1"), "destination", "hidden"]),
    ("closure_arg_move_captures", 9, 35, 0, [("spawn", "map"), "source", "row", "lane"]),
    ("closure_arg_move_captures", 9, 35, 1, [("p.name", "p.nick"), "row", "lane"]),
    (bag, 8, 22, 0, [("self.n", "self.other")], 138),
    (bag, 8, 22, 0, ["hidden", "role", "row", "column"]),
    (bag, 10, 22, 0, [("unique", "shared"), "lane", "column"]),
    ("cursor_for_list_iter_2023", 12, 8, 0, [("self.next", "self.val"), "hidden", "column"]),
    (pair, 3, 11, 0, [("pair.0", "pair.1"), "row", "source", "hidden"]),
    (pair, 3, 12, 1, [("All fields", "Some fields"), "column", "role", "row"]),
    ("combos/closure_captures_ref_field_by_copy_not_whole_struct", 7, 20, 0,
        [("view.slice", "view.count"), ("Copy", "Move"), "source", "hidden"]),
    ("combos/closure_captures_field_by_mut_for_destr_assign", 7, 10, 0, [("p.b", "p.a"), "source", "row"]),
    ("combos/ed2024_closure_captures_disjoint_fields_through_nested_box", 6, 14, 0,
        [("bb.a", "bb.b"), "destination", "hidden", "role"]),
    ("combos/ed2024_move_closure_copy_field_leaves_noncopy_sibling", 7, 2, 0, [("Copy", "Move"), "lane", "row"]),
    ("rv3_part_loan_titles", 21, 20, 0, [("s.r", "s.x"), "source", "role"]),
    ("rv3_part_loan_titles", 21, 21, 0, [("s.x", "s.r"), "destination"]),
    (two, 6, 13, 0, [("p.a", "p.b"), "source", "row"]),
    (two, 6, 14, 0, [("p.b", "p.a"), "source", "hidden"]),
])
