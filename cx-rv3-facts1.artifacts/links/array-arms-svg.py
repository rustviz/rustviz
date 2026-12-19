"""Edit specific positions and arms in actual array pattern panels."""
from svg_replays import run
from covered_strokes import obscured

a = "combos/guard_with_slice_pattern_array_move"
b = "d2_projected_drop_outcomes"
c = "slice_pattern_arms_1144"
d = "slice_patterns_all_elems_1302"
e = "edition2024/assignment_review_p4"
f = "known_bugs/1711_struct_inner_move_chain"
g = "known_bugs/1711_struct_inner_moves"
h = "scope_drop_review"
i = "slice_elem_moves_1285"
j = "edition2024/assignment_replacements_p4"
k = "combos/slice_pat_vs_struct_reinit_impossibility"
obscured(a, 3, 2, 2)
run([
    (a, 3, 2, 0, [("is false", "is true"), ("arr[1]", "arr[0]"), "destination"]),
    (a, 3, 1, 1, [("owns", "loses"), ("arr[1]", "arr[0]"), "row", "column"]),
    (a, 3, 2, 2, [("arr[1]", "arr[0]"), "role"]),
    (a, 3, 39, 0, [("a.len()", "b.len()"), ("arr[0]", "arr[1]"), "hidden"]),
    (a, 3, 41, 1, [("b.len()", "a.len()"), ("arr[1]", "arr[0]"), "role"]),
    (a, 3, 40, 2, [("arr[0]", "arr[1]"), "no-lane"]),
    (b, 16, 12, 0, [("take_first is true", "take_first is false"), "source"]),
    (b, 16, 21, 1, [("else branch", "if branch"), ("values[1]", "values[0]"), "hidden"]),
    (c, 3, 8, 0, [("arr[0]", "arr[1]"), ("Move", "Copy"), "role"]),
    (c, 3, 10, 2, [("arr[0]", "arr[1]"), "hidden"]),
    (c, 4, 8, 1, [("pair[0]", "pair[1]"), "lane"]),
    (c, 5, 11, 0, [("trio[0]", "trio[1]"), "row", "destination"]),
    (c, 5, 13, 1, [("trio[2]", "trio[1]"), "column"]),
    (c, 5, 13, 2, [("trio[0]", "trio[2]"), "hidden"]),
    (d, 5, 11, 0, [("rs[0]", "rs[1]"), "source"]),
    (d, 7, 14, 2, [("br[0]", "br[1]"), "row"]),
    (d, 8, 33, 0, [("c is true", "c is false"), "source", "lane"]),
    (d, 8, 9, 1, [("c is false", "c is true"), "column"]),
    (e, 13, 6, 0, [("boxed_array", "other"), "destination"]),
    (e, 13, 5, 2, [("[0]", "[1]"), "role"]),
    (f, 10, 2, 1, [("r.pair[0]", "r.pair[1]"), "row"]),
    (f, 10, 5, 2, [("r.pair[1]", "r.pair[0]"), "hidden"]),
    (g, 9, 6, 0, [("c is true", "c is false"), ("p.a[0]", "p.a[1]"), "source"]),
    (g, 9, 5, 2, [("p.a[0]", "p.a[1]"), "role"]),
    (h, 7, 8, 2, [("initialized", "dropped", "reinitializing", "dropping"), "no-lane"]),
    (i, 6, 12, 0, [("(n ", "(m "), ("is false", "is true"), "hidden"]),
    (j, 15, 25, 1, [("flag is true", "flag is false"), "role"]),
    (k, 3, 2, 0, [("arr[0]", "arr[1]"), "source", "lane"]),
])
