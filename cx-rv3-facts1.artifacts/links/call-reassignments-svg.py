"""A numbered result and a replacement inside a guard are different placements."""
from svg_replays import run

numbered = "rv3_issues/1723_five_calls_one_line"
branch = "known_bugs/1586_cond_last_use_repointed_after"
reinit = ("reinitializing it", "leaving it empty", "initialized again", "left empty")
old = ("drops the old value", "keeps the old value", "old value", "next value")
none = ("runs no destructor", "runs a destructor", "No destructor", "Destructor")
run([
    (numbered, 4, 3, 0, [("After the first", "After the fourth"), "hidden", "row"]),
    (numbered, 4, 9, 0, [("Before the second", "Before the third"), "column"]),
    (numbered, 4, 20, 0, [("from make", "from other"), "role"]),
    (numbered, 4, 27, 0, [old, ("After the fourth", "After the third"), "lane"]),
    ("rv3_mf2_staging_occurrences", 15, 11, 0, [("from make", "from check"), "hidden"]),
    (branch, 3, 19, 0, [reinit, ("is true", "is false"), "destination", "row"]),
    (branch, 4, 21, 1, [none, ("is true", "is false"), "column"]),
    (branch, 5, 18, 1, [("0 arm", "1 arm"), "no-lane"]),
    ("take_and_return", 4, 7, 0, [reinit, "source", "role", "hidden"]),
    ("shapes/v13_s22_shadow_in_loop_call", 4, 23, 1, [none, "hidden"]),
    ("match_guard_assign_then_move_603", 4, 11, 1, [old, ("matches Some", "matches None"), "no-lane"]),
    ("match_guard_assigns_247", 3, 26, 0, [("matches Some", "matches None"), "source"]),
    ("rv3_issues/1795_two_failing_guards_assign", 3, 27, 1, [old, ("0 matches", "1 matches"), "lane"]),
])
