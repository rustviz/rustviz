"""Real hover replays for element identity on starts, receipts and ends."""
from svg_replays import run

run([
    # The reachable dot shows the union of two coincident nodes. The
    # start words live on the call node. Edit it and the cited dot separately.
    ("array_of_mut_refs_1330", 8, 20, (0, [280]), [
        ("indexed element of k", "k"), ("println!", "print!")], 280),
    ("array_of_mut_refs_1330", 8, 20, 0, ["row", "lane", "role", "hidden", "column"]),
    ("array_of_mut_refs_1330", 8, 63, 0, [("ends", "continues"), "role", "row", "hidden"]),
    ("rv3_facts_untracked_loans", 13, 297, 0, [("*bytes", "bytes"), "column"]),
    ("edition2024/assignment_review_p4", 13, 32, (0, [428]), [("*boxed_array", "boxed_array")], 428),
    ("borrow_elem_vec_of_refs_894", 5, 15, 0, [
        ("indexed element of arr", "arr"), "source", "destination", "hidden", "lane"]),
    ("borrow_elem_vec_of_refs_894", 5, 15, 1, [("immutable", "mutable"), "role", "column"]),
    ("ref_write_through_local_mut_ref_1361", 17, 26, 0, [("for el", "for other"), "lane"]),
    ("array_elem_mut_ref_1319", 7, 13, 0, [("value behind", "data in"), "row", "column"]),
    ("aggregate_hold_end_1941", 12, 37, (0, [932]), [("copy.0", "copy.1"), ("read", "see")], 932),
    ("aggregate_hold_end_1941", 12, 38, 0, [("ends", "continues"), "lane", "hidden"]),
    ("mixed_stored_loans_exit_1884", 3, 24, 0, [("pair.0[…].1", "pair.0[…].0"), "row", "hidden"]),
    ("mixed_stored_loans_exit_1884", 3, 57, 0, [("pair.0[…].1", "pair.1[…].1"), "column"]),
    ("mixed_stored_loans_exit_1884", 4, 102, 0, [("is false", "is true"), "lane", "role"]),
    ("known_bugs/projected_receiver_loans_1898", 7, 24, 0, [("else branch", "then branch"), "row"]),
])
