"""Change only one form of the explicit numbered-drop clause, or its mark."""
from svg_replays import run

first = ("parameter 1", "parameter 2", "Parameter 1", "Parameter 2")
second = ("parameter 2", "parameter 1", "Parameter 2", "Parameter 1")
third = ("parameter 3", "parameter 1", "Parameter 3", "Parameter 1")
action = ("dropped", "left live")
run([
    ("folded_join_1966", 3, 2, 0, [first, action, "column", "role", "lane", "hidden", "row"]),
    ("known_bugs/1682_mixed_vec_elements", 4, 3, 0, [first, action, "hidden", "row"]),
    ("known_bugs/1689_kept_field_loans", 24, 2, 0, [first, "role", "lane", "row"]),
    ("param_ref_binding_own", 6, 16, 0, [first, action, "column", "lane", "hidden"]),
    ("param_ref_binding_own", 8, 21, 0, [first, "hidden", "role", "row"]),
    ("param_ref_value_column", 3, 41, 0, [second, action, "column", "hidden", "row"]),
    ("param_ref_value_column", 3, 36, 0, [first, action, "lane", "role"]),
    ("unbound_param_drop_1243", 6, 7, 0, [second, "row", "lane", "column"]),
    ("unbound_param_drop_1243", 6, 14, 0, [first, action, "role", "hidden"]),
    ("unbound_param_drop_1243", 7, 6, 0, [third, "column", "lane", "row"]),
    ("unbound_param_drop_1243", 8, 4, 0, [second, action, "column", "hidden"]),
    ("rv3_review_value_arguments", 10, 9, 0, [first, action, "role", "row"]),
])
