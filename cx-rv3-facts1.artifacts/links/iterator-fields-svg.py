from svg_replays import run

choice = "combos/continue_inside_if_let_chain_drops_moved_binding"
nested = "for_destructure_1390"
rest = "for_pattern_rest_drop_1434"
refs = "for_ref_copy_str"
first = ("first field", "second field")
second = ("second field", "first field")
bad = ("On each pass", "At the join")
move = ("receives", "loses", "Store ", "Ignore ")
kind = ("an immutable reference", "a mutable reference")
what = ("the value behind", "the name of")
run([
    (choice, 3, 21, 0, [("Option", "Result"), bad, first, "row"]),
    (choice, 3, 23, 1, [second, move, "hidden"]),
    (nested, 6, 244, 0, [("L18", "L17"), ("field name", "field tag"), "role"]),
    (nested, 6, 357, 1, [("first field of the first", "second field of the first"),
                         ("first field of the first", "first field of the second"), "column"]),
    (nested, 6, 361, 0, [("String", "str"), ("L22", "L23"), second, "lane"]),
    (rest, 7, 42, 0, [("String", "Guard"), first, bad, "hidden"]),
    (rest, 7, 257, 1, [("field name", "field n"), ("L24", "L25"), "column"]),
    ("one_line_diamond_1306_1308_1309", 21, 26, 1, [("third field", "second field"), "row", "role"]),
    ("one_line_nested_fork_1278", 12, 24, 1, [second, bad, "column"]),
    (refs, 3, 82, 0, [kind, what, "hidden"]),
    (refs, 3, 208, 1, [("after another ends", "before another ends"), what, first, kind, "row"]),
    (refs, 3, 314, 0, [kind, ("L17", "L13"), what, "role"]),
])
