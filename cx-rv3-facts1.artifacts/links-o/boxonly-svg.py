"""The Box call survives reading only on the right branch, slot and exit."""
from svg_replays import run

run([
    ("box_field_move_all", 6, 11, 0, [("destructor", "constructor"), "hidden", "column", "row", "role", "lane"]),
    ("known_bugs/1699_try_projected_place", 4, 35, 0, [("allocation", "container"), ("for moved", "for value"), "row", "column", "hidden"]),
    ("box_rebox_branch_1220", 3, 12, 0, [("old value", "new value"), ("c is true", "c is false"),
                                        "hidden", "row", "lane"]),
    ("box_zst_drop_1608", 8, 8, 0, [("destructor", "constructor"), "column", "role"]),
    ("box_contents_returned_1191", 4, 3, 0, [("destructor", "constructor"), "hidden", "row"]),
    ("box_list_while_let_link_only_2018", 5, 23, 0, [("On each pass, ", "On this path, "), "hidden"]),
    ("rv3_issues/1699_try_box_deref_early_drop", 3, 26, 0,
     [("takes the early exit", "succeeds"), "row", "hidden", "lane"]),
    ("rv3_issues/1699_try_box_deref_early_drop", 3, 23, 0,
     [("succeeds", "takes the early exit"), "row", "column", "hidden"]),
])
