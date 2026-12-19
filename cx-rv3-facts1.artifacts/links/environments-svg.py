from svg_replays import run

arm = "closure_capture_arm_tail_1523"
drop = "closure_capture_drops_1148"
held = "known_bugs/1689_kept_field_loans"
run([
    ("alias_d_slot_capture", 5, 53, 0, [("*m", "m"), "row", "source", "destination", "lane", "hidden", "role"]),
    ("borrow_wording_review_1909", 40, 494, 0, [("unique", "shared"), "role", "column", "row"]),
    ("known_bugs/1627_closure_unique_capture", 5, 22, 0, [("unique immutable", "mutable"), ("apply", "keep"), "hidden"]),
    ("rv3_issues/1716_closure_unique_capture_of_struct", 3, 11, 0, [("unique", "shared"), "lane", "destination"]),
    ("loan_returned_in_one_arm_1417", 3, 6, 0, [("*b", "b"), "source", "row"]),
    (arm, 3, 8, 0, [("flag is true", "flag is false"), ("a mutable", "an immutable"), "lane", "hidden"]),
    (arm, 7, 7, 0, [("0 arm", "1 arm"), "row", "destination"]),
    (drop, 5, 4, 0, [("mutable reference in r", "immutable reference in r", "from r", "from f"), "source", "destination"]),
    (drop, 5, 4, 1, [("moved", "copied"), "hidden", "lane"]),
    (drop, 7, 6, 1, [("c is true", "c is false"), "row", "column"]),
    ("bkfix3_review", 15, 27, 0, [("passed to map", "passed to run"), "destination", "role", "hidden"]),
    ("bkfix3_review", 27, 2, 1, [("until", "after"), "row"]),
    ("boxed_closure_borrow_1104", 18, 11, 0, [("*r", "r"), ("immutably", "mutably"), "hidden", "column", "role"]),
    # Both the dot and the coincident call icon supply the sentence.
    (held, 45, 9, 0, [("requires mut", "needs no mut")], 667),
    (held, 45, 9, 0, ["lane", "column"]),
    (held, 23, 4, 0, [("closure_may_go_unused::ignore", "another::ignore"), "row"]),
    ("closure_arg_move_captures", 9, 10, 0, [("Copy from n", "Copy from v"), ("requires a", "never needs a"), "hidden"]),
    (held, 69, 79, 0, [("shared_pair", "pass"), "row", "destination"]),
    ("known_bugs/1627_closure_captures_review", 10, 47, 0, [("Copy from k", "Move from k"), "source", "hidden"]),
    ("combos/closure_panic_inside_fnonce_drops_remaining_captures", 8, 5, 0, [("boom to", "a to"), "role", "hidden", "lane"]),
])
