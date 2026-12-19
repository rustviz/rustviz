from svg_replays import run

agg = "borrow_through_aggregate_1340"
held = "known_bugs/1689_kept_field_loans"
split = "combos/split_mut_method_returns_disjoint_refs_from_one_self"
run([
    ("alias_d_copy", 7, 11, 0, [("*c", "*d"), ("field a", "field b"), "source", "destination", "row", "hidden", "role", "lane"]),
    ("alias_d_copy", 7, 10, 1, [("*d", "*c"), "hidden"]),
    (agg, 22, 6, 0, [("Some payload", "Ok payload"), "source", "row", "lane"]),
    (agg, 30, 6, 0, [("a mutable reference", "an immutable reference", "(mutable)", "(immutable)"), "destination", "hidden"]),
    ("rv3_issues/1687_mut_elem_reborrowed_returned_tuple", 3, 6, 0, [("immutable", "mutable"), "source", "role"]),
    (agg, 36, 10, 0, [("trim", "len"), "role", "row", "destination", "lane", "hidden"]),
    (agg, 36, 9, 1, [("second field", "first field"), "role", "hidden", "row"]),
    (agg, 24, 8, 1, [("Ok payload", "Some payload"), "hidden", "lane"]),
    (agg, 24, 7, 0, [("first field", "second field"), "hidden", "source"]),
    ("pattern_ref_several_lenders", 3, 37, 0, [("else branch", "then branch"), "lane", "source", "row"]),
    ("shapes/v13_s27_slice_pattern_first_last", 3, 60, 0, [("2+ elements", "0 elements"), "role", "lane"]),
    (held, 18, 16, 0, [("f’s result", "g’s result"), "source", "destination", "row", "hidden"]),
    (held, 66, 17, 0, [("first field", "second field"), "source"]),
    (held, 66, 17, 1, [("second field", "first field"), "hidden"]),
    (split, 7, 12, 0, [("self.a", "self.b"), ("first field", "second field"), "hidden", "role", "column", "row", "lane"]),
    (split, 7, 11, 2, [("self.b", "self.a"), "column", "row"]),
    ("borrow_struct_field_overwrite_call", 25, 8, 1, [("self.s", "self.t"), "column", "hidden", "lane"]),
    ("issue_1909_aggregate_move", 3, 3, 2, [("second field", "first field"), "row", "destination"]),
    ("issue_1909_aggregate_move", 3, 3, 1, [("moved", "copied"), "column", "hidden"]),
    ("combos/nested_match_scrutinee_temps_drop_inner_first", 8, 5, 1, [("second field", "third field"), "lane"]),
    (agg, 15, 5, 1, [("constant", "variable"), "hidden", "row"]),
    ("struct_literal_moves_1143", 40, 8, 0, [("field name", "field other"), "source"]),
])
