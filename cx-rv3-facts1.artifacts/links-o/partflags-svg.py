"""Mutate the site, specific array index, flag condition and retained sibling on actual SVGs."""
from svg_replays import run

parts = ("still need dropping", "were moved", "Only initialized", "All")
guard = ("a drop flag", "a constant", "flag is set", "flag is clear")
field = ("only if it still holds a value", "even if moved", "if initialized", "if moved")
run([
    ("slice_elem_moves_1285", 6, 116, 0, [parts, ("arr[2]", "arr[3]"), "hidden", "lane", "column"]),
    ("slice_elem_moves_1285", 6, 133, 2, [guard, ("arr[1]", "arr[2]"), "role", "row"]),
    ("slice_patterns_all_elems_1302", 7, 118, 1, [("br[1]", "br[0]"), guard, "lane", "hidden"]),
    ("slice_patterns_all_elems_1302", 8, 111, 1, [("am[1]", "am[0]"), parts, "row", "role"]),
    ("d2_projected_drop_outcomes", 16, 41, 2, [("values[1]", "values[0]"), guard, "column", "hidden"]),
    ("edition2024/assignment_replacements_p4", 15, 48, 1, [("array[1]", "array[0]"), parts, "role", "lane"]),
    ("combos/guard_with_slice_pattern_array_move", 3, 53, 1, [("arr[0]", "arr[1]"), guard, "row", "lane"]),
    ("combos/slice_pat_range_at_bind_with_move", 3, 41, 1, [("rows[1].1", "rows[1].0"), "column", "role", "hidden"]),
    ("rv3_table_titles_1848", 25, 77, 0, [("t.a", "t.c"), "row", "hidden", "lane"]),
    ("rv3_table_titles_1848", 25, 85, 1, [("t.b", "t.c"), field, "role", "column"]),
    ("rv3_facts_review_1833", 34, 43, 1, [("t.0", "t.2"), "column", "role", "lane"]),
    ("known_bugs/1595_struct_arm_parts_moved", 21, 18, 0, [("inner.x", "inner.y"), "hidden", "role", "lane"]),
    ("known_bugs/1595_struct_arm_parts_moved", 21, 18, 1, [field, "hidden", "column", "row"]),
])
