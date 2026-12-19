"""Remove an explicit closure cue, address, edge, actor or pointer anchor."""
from svg_replays import run

cue = ("Inside the closure", "Outside the closure")
start = ("starts here", "stops here", "borrowed", "moved")
run([
    ("alias_d_capture", 9, 1, 0, [cue, start, "hidden", "role", "column"]),
    ("known_bugs/1689_kept_field_loans", 46, 1, 0, [("captured left", "captured right"), "row", "lane", "role"]),
    ("rv3_issues/1659_map_ignoring_closure_b", 4, 2, 0, [cue, start, "column", "hidden"]),
    ("unwind_paths_1884", 10, 3, 0, [("mutable", "immutable"), "lane", "row", "hidden"]),
    ("match_with_closure_arms", 5, 2, 1, [cue, ("ends", "starts"), "lane", "role", "row"]),
    ("approx_closure_body_133", 5, 2, 1, [("show", "other"), "hidden", "column", "lane"]),
    ("bkfix3_review", 28, 9, 1, [("take", "other"), ("ends", "starts"), "role", "column"]),
    ("combos/closure_in_loop_uses_mem_replace_to_stay_fnmut", 5, 13, 1, [
        ("replace", "other"), "row", "lane", "hidden"]),
    ("approx_closure_body_133", 6, 1, 0, [cue, ("captured f", "captured x"), "role", "column"]),
    ("closure_value_not_resource", 11, 2, 0, [start, "row", "hidden", "lane"]),
    ("approx_closure_body_133", 7, 3, 1, [("ends", "starts"), "role", "hidden", "column"]),
    ("closure_value_not_resource", 11, 8, 1, [("captured push", "captured pop"), cue, "column", "row", "lane"]),
])
