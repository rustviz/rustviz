"""Partial moves through a Box, including every visible copy of the state on one branch."""
from svg_replays import run

branch = "box_field_move_branch"
pat = "box_partial_move_match_892"
reassign = "box_payload_reassign_893"
run([
    ("box_field_move", 8, 10, 0, [("to s in take", "to t in take"), "source", "row"]),
    ("box_field_move", 8, 12, 1, [("b.name", "b.tag"), "column", "hidden"]),
    ("box_field_move", 8, 10, 2, [("b.age", "b.name"), "hidden", "role"]),
    ("box_field_move_all", 6, 7, 2, [("can’t use", "can use", "No whole use", "Whole use"), "source"]),
    (branch, 7, 14, 0, [("c is true", "c is false"), "row"]),
    (branch, 7, 14, 1, [("c is true", "c is false"), "no-lane"]),
    (branch, 7, 14, 2, [("b.tag", "b.name"), "no-lane"]),
    (branch, 7, 14, 3, [("b.tag", "b.name"), "row"]),
    (branch, 7, 16, 4, [("b.name", "b.other"), "source"]),
    (branch, 7, 16, 5, [("b.name", "b.other"), "lane"]),
    ("box_partial_move_890", 12, 131, 3, [("bq.s", "bq.k"), "hidden"]),
    (pat, 6, 7, 0, [("b7.0", "b7.1"), "destination"]),
    (pat, 6, 338, 1, [("bq.b", "bq.a"), "lane", "role"]),
    (pat, 6, 83, 2, [("b2.1", "b2.0"), "source"]),
    (pat, 6, 281, 3, [("bp.a", "bp.b"), "column"]),
    (reassign, 7, 166, 0, [("b3.0", "b3.1"), "hidden"]),
    (reassign, 7, 246, 1, [("bp.a", "bp.b"), "source"]),
    ("box_payload_whole_move_898", 4, 300, 3, [("k == 1", "k == 0"), "lane"]),
    ("edition2024/assignment_replacements_p4", 15, 21, 1, [("drop", "other"), "row"]),
    ("shapes/cr_p11c_rec_move_field", 5, 7, 2, [("n.next", "n.other"), "hidden"]),
])
