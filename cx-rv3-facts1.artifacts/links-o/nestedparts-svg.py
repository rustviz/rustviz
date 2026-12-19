"""Change one child axis, moved name, branch, or operation in the live SVG."""
from svg_replays import run

inner = "known_bugs/1711_struct_inner_moves"
move = ("was moved out", "was copied")
drop = ("Rust drops", "Rust keeps")
box = ("destructor", "initializer")
slot = ("p.a[1]", "p.a[0]")
try_path = ("When ? takes the early exit", "When ? succeeds")
run([
    ("early_return_field_1141", 15, 19, 0, [("When c is true", "When c is false"), move, "hidden", "lane"]),
    ("early_return_field_1141", 15, 33, 0, [("o.inner.tag", "o.inner.first"), drop, "column", "row"]),
    ("known_bugs/1595_struct_arm_parts_moved", 43, 28, 0, [("ap.xs[1]", "ap.xs[0]"), move, "role", "hidden"]),
    (inner, 8, 12, 0, [slot, ("*p.q", "p.q"), "column", "row"]),
    (inner, 8, 20, 1, [box, ("p.q", "p.z"), "role", "hidden"]),
    (inner, 11, 63, 0, [try_path[::-1], ("p.z", "p.q"), "lane", "row"]),
    (inner, 11, 39, 1, [try_path[::-1], box, "column", "lane"]),
    (inner, 11, 44, 0, [try_path, slot, "role", "lane"]),
    (inner, 11, 57, 1, [try_path, box, "lane", "row", "hidden"]),
    ("rv3_issues/1711_struct_array_elem_and_box_content_moved", 8, 22, 1, [box, "column", "row"]),
    ("rv3_table_titles_1848", 20, 81, 0, [slot, move, "hidden"]),
    ("struct_partial_move_nested", 9, 122, 0, [("o.inner.y", "o.inner.x"), drop, "role", "hidden"]),
])
