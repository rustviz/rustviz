"""Hide an entire group of coincident field strokes and alter both losses."""
from svg_replays import run
from covered_strokes import obscured

a = "known_bugs/1711_struct_inner_moves"
b = "rv3_issues/1711_struct_array_elem_and_box_content_moved"
c = "rv3_table_titles_1848"
obscured(a, 9, 8, 1)
run([
    (a, 8, 4, 0, [("*p.q", "p.q"), ("Move", "Copy"), "row", "source", "destination"]),
    (a, 8, 3, 1, [("*p.q", "p.q"), "hidden", "lane"]),
    (a, 8, 6, 2, [("p.a[0]", "p.a[1]"), ("p.z", "p.q"), "role"]),
    (a, 9, 8, 0, [("c is true", "c is false"), ("drop", "keep"), "hidden"]),
    (a, 9, 7, 1, [("*p.q", "p.q"), "role", "row"]),
    (a, 9, 10, 6, [("p.a[0]", "p.z"), ("*p.q", "*p.z"), "no-lane"]),
    (a, 10, 4, 0, [("drop", "keep"), "source", "lane"]),
    (a, 10, 5, 1, [("p.q", "p.z"), "row"]),
    (a, 10, 7, 2, [("p.z", "p.a"), "hidden"]),
    (a, 11, 5, 0, [("from *p.q", "from p.q"), "role", "hidden"]),
    (a, 11, 7, 1, [("p.q", "p.z"), "lane"]),
    (b, 8, 3, 0, [("*p.q", "*p.a"), "row"]),
    (b, 8, 4, 2, [("p.a[0]", "p.a[1]"), ("p.z", "p.q"), "hidden"]),
    (c, 20, 4, 0, [("Move", "Copy"), "source"]),
    (c, 20, 6, 2, [("*p.q", "p.q"), "role", "lane"]),
])
