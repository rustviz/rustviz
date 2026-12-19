"""The giver and the receiver must agree on the full nested field."""
from svg_replays import run

a = "struct_literal_moves_1143"
b = "struct_literal_moves_1173"
run([
    (a, 23, 7, 0, [("name", "text"), "hidden", "role"]),
    (a, 23, 3, 1, [("1 field", "2 fields"), "column"]),
    (a, 23, 7, 2, [("a4", "a5"), "row", "lane"]),
    (a, 33, 51, 0, [("a14", "a15"), "lane", "column"]),
    (a, 33, 59, 1, [("old value in o14", "old value in o15", "Old value in o14", "Old value in o15"),
                    "row", "hidden"]),
    (a, 33, 55, 2, [("Some payload", "None payload"), "role", "column"]),
    (a, 34, 10, 0, [("t15.1", "t15.0"), "role", "row"]),
    (a, 34, 6, 1, [("Field name", "Field text", "field name", "field text"), "hidden", "column"]),
    (b, 12, 63, 0, [("Write payload", "Quit payload"), "row", "lane"]),
    (b, 12, 69, 1, [("drops the old", "retains the old", "dropped", "retained"), "hidden"]),
    (b, 12, 65, 2, [("from a2", "from a1"), "column", "role"]),
    (b, 12, 110, 0, [("Write payload", "Quit payload"), "lane"]),
    (b, 12, 115, 1, [("Some variant", "None variant"), "hidden", "row"]),
    (b, 12, 111, 2, [("Some payload", "None payload"), "column"]),
])
