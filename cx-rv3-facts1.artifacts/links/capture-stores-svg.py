"""Check both words of the closure cue and the selectable outer column."""
from svg_replays import run

f = "known_bugs/1689_kept_field_loans"
g = "match_with_closure_arms"
run([
    ("alias_d_capture", 9, 2, 0, [("captured t ", "captured x "), "hidden", "row"]),
    ("approx_closure_body_133", 5, 4, 0, [("Inside the closure", "After the closure"), "column", "lane"]),
    ("approx_closure_body_133", 6, 4, 0, [("immutable", "mutable"), "role", "hidden"]),
    ("closure_value_not_resource", 11, 3, 0, [("captured push", "captured other"), "row", "lane"]),
    ("combos/closure_in_loop_uses_mem_replace_to_stay_fnmut", 5, 4, 0,
     [("captured cur", "captured other"), "column", "role"]),
    (f, 46, 2, 0, [("captured left", "captured right"), "lane", "hidden"]),
    (f, 47, 2, 0, [("captured right", "captured left"), "lane", "column"]),
    (g, 5, 4, 0, [("Inside the closure", "After the closure"), "lane", "row"]),
    (g, 6, 4, 0, [("Inside the closure", "After the closure"), "lane", "role"]),
    ("unwind_paths_1884", 10, 8, 0, [("captured text", "captured slot"), "column", "hidden"]),
])
