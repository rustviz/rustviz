"""A call from a repeated loop binding needs its arrow and loss dot."""
from svg_replays import run

f = "for_element_move_forms"
g = "borrow_ends_from_facts_review"
run([
    (f, 4, 38, 0, [("On each pass", "After the loop"), "row", "hidden", "column"]),
    (f, 4, 39, 1, [("from w", "from v"), ("_s", "_r"), "source", "lane"]),
    (f, 4, 132, 0, [("w’s resource", "z’s resource", "w moved", "z moved"), "lane", "column"]),
    (f, 4, 135, 1, [("yields an item", "ends"), "destination", "hidden"]),
    (f, 4, 183, 0, [("L18", "L22"), "role", "row"]),
    (f, 4, 185, 1, [("L18", "L9"), "lane", "role"]),
    (f, 4, 225, 0, [("consume", "take"), "column", "hidden"]),
    (f, 4, 226, 1, [("L22", "L18"), "source", "row"]),
    (g, 4, 65, 0, [("into drop", "into take"), "column", "role"]),
    (g, 4, 68, 1, [("mutable reference in x", "immutable reference in x", "from x", "from y"),
                   "hidden", "row", "destination"]),
])
