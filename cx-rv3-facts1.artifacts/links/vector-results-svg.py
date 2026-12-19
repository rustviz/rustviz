"""Change the actual builder, return sign and individual field receipts."""
from svg_replays import run

two = "temporary_drop_if_while_for"
mixed = "known_bugs/1682_mixed_vec_elements"
made = "known_bugs/1682_vec_macro_element_move"
vector = ("vec!", "other!")
source = ("String::from", "String::new")
fmt = ("format!", "print!")
first = ("0 of the return value", "1 of the return value")
second = ("1 of the return value", "0 of the return value")
run([
    (two, 4, 11, 0, [vector, "row", "hidden"]),
    (two, 4, 1, 1, [first, source, "role"]),
    (two, 4, 4, 0, [vector, "source"]),
    (two, 4, 2, 1, [second, source, "hidden"]),
    (two, 4, 5, 1, ["lane", "row"]),
    ("nfix1_opened_drop", 15, 18, 0, [("Vec", "array"), "lane", "source"]),
    ("vec_macro_moves", 4, 10, 0, [("Vec", "array"), "role", "destination"]),
    (mixed, 7, 22, 0, [("flag", "other"), "hidden"]),
    (mixed, 7, 16, 0, [("true", "false"), "row"]),
    (mixed, 7, 12, 1, [second, fmt, "role"]),
    (mixed, 7, 33, 1, [first, fmt, ("else", "first")]),
    (mixed, 5, 18, 0, [vector, ("moved", "copied")]),
    (mixed, 5, 22, 0, ["hidden", "lane"]),
    (mixed, 5, 21, 0, ["column", "row"]),
    (mixed, 5, 11, 2, [fmt, ("dst[0]", "dst[1]")]),
    (made, 4, 59, 0, [vector, "role"]),
    (made, 4, 44, 2, [fmt, ("v[0]", "v[1]")]),
    (made, 13, 12, 1, [fmt, ("lv[1]", "lv[2]"), "row"]),
    ("get_mut_write_861", 6, 286, 1, [source, ("b.items[0]", "b.other[0]"), "role"]),
    ("for_head_moved_1129_1164", 15, 130, 1, [source, ("pair.0[0]", "pair.1[0]"), "column"]),
    ("shared_iter_loop_1081", 10, 7, 1, [("String::new", "String::from"), vector, "hidden"]),
    ("holder_borrows_1094", 6, 35, 0, [vector, ("moved", "copied"), "column"]),
])
