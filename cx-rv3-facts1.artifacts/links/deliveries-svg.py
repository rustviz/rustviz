"""The copy alone cannot replace the proof of a damaged delivery."""
from svg_replays import run

run([
    ("basic_match", 9, 11, 1, [("Apple payload", "Pear payload"), "hidden", "row", "lane", "role", "column"]),
    ("constructor_provenance_st2", 9, 69, 1, [("nest.1[0]", "nest.1[1]"), "row"]),
    ("copy_sources_and_returns", 14, 28, 1, [("Some payload", "None payload"), "column"]),
    ("known_bugs/1732_stored_loan_kinds", 10, 12, 1, [("x[0]", "x[1]"), "hidden"]),
    ("p4_join_review", 6, 30, 1, [("second field", "first field"), "lane"]),
    ("inline_exit_nested_body", 3, 7, 0, [("first field", "second field"), "role"]),
    ("rv3_issues/1732_extend_mixed_tuple", 3, 13, 0, [("element 0", "element 1"), "hidden"]),
    ("reassign_same_loan_1497_1517", 3, 4, 1, [("receives a copy of r", "receives a copy of s",
                                             "Store a copy of r", "Store a copy of s"), "column"]),
])
