"""Visible producer, slot, direction, status and repeated applications."""
from svg_replays import run

repeat = "let_literal_fresh_elements"
refs = "borrow_through_aggregate_1340"
run([
    (repeat, 4, 0, 0, [("first field", "second field"), ("make", "take"), "row", "hidden"]),
    (repeat, 4, 4, 0, [("second field", "first field"), "role", "lane"]),
    (repeat, 4, 15, 0, [("moves", "copies", "Move", "Copy"), "destination"]),
    (refs, 52, 394, 0, [("copies", "moves", "Copy", "Move"), "hidden", "row"]),
    (refs, 52, 453, 0, [("sliced", "trimmed"), "lane"]),
    (refs, 52, 454, 0, [("third field", "second field"), "role"]),
    ("destructure_assign_literal_temp_1387", 9, 1, 0, [("field y", "field x"), "hidden"]),
    ("scrutinee_literal_move_1362", 7, 135, 0, [("field b", "field a"), "destination"]),
    ("temporary_cow_drop_1780", 6, 10, 0, [("from_utf8_lossy", "from_utf8"), "row"]),
    ("temporary_drop_macros_literals", 7, 13, 0, [("String::new", "String::from"), "hidden"]),
    ("combos/refcell_borrow_copy_extracts_value_releasing_guard", 8, 26, 0,
     [("second field", "first field"), "lane"]),
    ("constructor_provenance_st2", 9, 227, 0, [("number 4", "number 3"), "source", "destination"]),
    ("constructor_provenance_st2", 9, 233, 1, [("can’t use", "can use", "Unusable", "Usable"), "column"]),
])
