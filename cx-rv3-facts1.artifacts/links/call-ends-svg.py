from svg_replays import run

proj = "aggregate_hold_end_1941"
fmt = "aggregate_operand_loans_1657"
run([
    (proj, 5, 14, 0, [("copy.0", "copy.1"), ("read", "write"), "hidden", "row", "lane", "role", "column"]),
    (proj, 11, 23, 0, [("copy.first", "copy.second"), "column"]),
    (proj, 12, 64, 0, [("copy.1.0", "copy.1.1")]),
    ("double_deref_receiver_952", 12, 2, 0, [("**d", "*d"), "row"]),
    ("field_through_box_2025", 9, 4, 0, [("created for l", "created for h"), ("b.s", "b.t")]),
    ("combos/ref_in_struct_borrows_through_option_box_deref", 8, 16, 0, [("Some arm", "None arm"), "lane"]),
    ("fubatch2_two_slot_tuple_reborrow", 3, 11, 0, [("slots.0", "slots.1"), "column"]),
    ("advanced_deref3", 3, 15, 0, [("println!", "eprintln!"), "row"]),
    (fmt, 31, 131, 0, [("borrow of b", "borrow of c"), ("for formatting ends", "for storing ends"),
                       "hidden", "row", "role", "column", "lane"]),
    (fmt, 20, 85, 0, [("borrow of *r", "borrow of r"), "hidden"]),
    ("copy_part_borrow_value_1233", 6, 96, 0, [("println!", "print!"), "role"]),
    ("edition2024/match_if_let_guard_moves_247", 3, 65, 0, [("len()", "capacity()")]),
])
