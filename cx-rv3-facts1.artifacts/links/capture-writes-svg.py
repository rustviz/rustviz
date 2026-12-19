from svg_replays import run

pair = "combos/closure_captures_field_by_mut_for_destr_assign"
run([
    (pair, 8, 14, 0, [("p.a", "p.b"), "column", "hidden", "role", "lane", "row"]),
    (pair, 8, 19, 0, [("p.b", "p.a"), ("Inside the closure", "Outside the closure")]),
    ("closure_field_capture_through_ref_1093", 11, 8, 0, [("self.n", "self.other"), "row", "column"]),
    ("alias_d_slot_capture", 6, 5, 0, [("*m", "m"), ("FnMut", "FnOnce"), "role"]),
    ("borrow_wording_review_1909", 41, 5, 0, [("captured *p", "captured p"), "hidden"]),
    ("cursor_for_list_iter_2023", 13, 7, 0, [("self.next", "self"), "lane"]),
    ("rv3_capture_body_writes", 6, 6, 0, [("behind", "next to"), "hidden", "column"]),
    ("rv3_capture_body_writes", 7, 6, 0, [("writes", "reads", "written", "read"), "row"]),
    ("rv3_part_loan_titles", 22, 10, 0, [("s.r", "s.x"), "column"]),
    ("rv3_issues/1716_closure_unique_capture_of_struct", 4, 51, 0, [("field r", "field t"), "hidden"]),
    ("known_bugs/1627_closure_unique_capture", 7, 47, 0, [("captured r", "captured s")]),
    ("rv3_call_holder_review", 55, 4, 0, [("captured x", "captured y")]),
])
