"""The call and dot contribute different clauses to the merged hover."""
from svg_replays import run

a = "crfix2_repeat_array_slot"
b = "nfix1_neon_p36_element_receiver"
c = "nfix1_receiver_element"
first = ("[0]", "[1]")
second = ("[1]", "[0]")
last = ("direct use", "second use")
run([
    (a, 3, 35, 0, [first, ("*arr", " arr"), "hidden", "row", "role"]),
    (a, 3, 37, 1, [first, ("*arr", " arr"), "column", "lane"]),
    (a, 3, 50, 0, [second, ("len", "sum"), "lane", "source"]),
    (a, 3, 52, 1, [second, ("len", "sum"), "hidden", "role", "row"]),
    (b, 3, 191, 0, [first, ("this iterator", "that iterator"), "row", "source"]),
    (b, 3, 193, 1, [first, ("this iterator", "that iterator"), "lane", "role"]),
    (b, 3, 208, 0, [second, last, "hidden", "column"]),
    (b, 3, 211, 1, [second, ("len", "sum"), "row", "column"]),
    (c, 3, 67, 0, [first, ("each pass", "next pass"), "role", "column"]),
    (c, 3, 69, 1, [first, ("each pass", "next pass"), "hidden", "source"]),
    (c, 3, 84, 0, [second, last, "lane", "role"]),
    (c, 3, 87, 1, [second, ("pair", "fork"), "row", "column"]),
])
