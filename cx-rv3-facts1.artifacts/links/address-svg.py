from svg_replays import run

run([
    ("repoint_review", 6, 15, 0, [("a in pick", "b in pick"), ("&amp;amp;a", "&amp;amp;b"),
                                 "hidden", "lane", "role", "row", "column"]),
    ("repoint_review", 6, 23, 0, [("pick", "read")]),
    ("alias_d_replace", 8, 19, 0, [("2 of replace", "1 of replace")], 66),
    ("alias_d_tie", 9, 27, 0, [("s.len() &amp;gt; 1", "s.len() &amp;gt; 2")], 162),
    ("edition2024/rv3_1969_00016", 19, 195, 0, [("a in longest", "b in longest")], 284),
    ("combos/struct_update_forbidden_on_drop_struct_even_for_copy_fields", 9, 14, (0, [27]),
     [("old in clone_with_name", "new in clone_with_name")], 27),
])
