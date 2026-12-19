"""Mutate one use at a time and replay both styles in the viewer."""
from svg_replays import run
from repointed_cases import chronological


def earlier(name):
    return ("of the reference in " + name + ".", "of a different variable.",
            "direct use of " + name + ".", "direct use of another variable.")


current = ("current reference", "caller’s reference")
cases = [
    ("fork_release_marks_1884", 6, 16, 0, [earlier("r"), current, "column", "lane", "hidden"]),
    ("join_dot_fallback_1612", 5, 31, 1, [current, "role", "row", "hidden"]),
    ("repoint_review", 7, 56, 1, [earlier("r"), "column", "role", "lane"]),
    ("repoint_review", 23, 29, 0, [current, "hidden", "role", "row"]),
    ("repoint_between_identical_calls_1668", 3, 8, 0, [earlier("r"), "hidden", "row", "column"]),
    ("repoint_occurrences", 4, 50, 1, [current, "role", "lane", "hidden"]),
    ("repoint_review", 6, 47, 0, [earlier("r"), "role", "lane", "row"]),
    ("repoint_review", 9, 70, 1, [current, "hidden", "column", "row"]),
    ("rv3_issues/1668_repoint_read_oneline", 3, 53, 0, [current, earlier("r"), "role", "lane"]),
    ("rv3_issues/1742_copy_chain_over_four_c", 3, 32, 1, [earlier("x"), current, "column", "row"]),
    ("rv3_issues/1847_join_copied_both_ways", 3, 17, 0, [earlier("a5"), "role", "row", "hidden"]),
]
if chronological():
    cases.append(("nrfix2_twophase_repoint", 7, 138, 1, [earlier("p"), "column", "role", "lane"]))
run(cases)
