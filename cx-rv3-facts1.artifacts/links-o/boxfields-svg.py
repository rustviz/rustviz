"""A single bad mark on the path must withdraw the grouped drop proof."""
from svg_replays import run

run([
    ("box_field_move", 8, 14, 0, [("Box destructor", "Box constructor"), "lane", "column", "hidden", "row"]),
    ("box_field_move", 8, 14, 1, [("b.tag", "b.name"), "column", "hidden", "row", "role"]),
    ("box_field_move_branch", 7, 20, 1, [(" only if it still holds a value.", ".", " if initialized.", "."),
                                        ("b.name", "b.tag"), "hidden", "row"]),
    ("box_field_move_branch", 7, 29, 2, [("b.tag", "b.name"), "lane", "hidden"]),
    ("box_field_move_branch", 7, 31, 0, [("destructor", "constructor"), "hidden"]),
    ("box_list_while_let_2018", 6, 85, 1, [("On each pass, ", "On this path, "), "hidden"]),
])
