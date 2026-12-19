from svg_replays import run

run([
    ("advanced_deref", 3, 16, 0, [("*z", "*other"), "column", "row"]),
    ("advanced_deref", 3, 16, 1, [("to c", "to d"), ("y point", "x point", "y now", "x now"), "role", "hidden"]),
    ("advanced_deref3", 3, 21, 1, [("through b", "through c"), "row", "lane"]),
    ("alias_d_slot_raw", 3, 8, 0, [("*second", "*first"), "column", "hidden"]),
    ("borrow_into_element", 6, 10, 0, [("h.r", "h.s"), "column", "role"]),
    ("borrow_stored_through_local_ref", 11, 27, 1, [("o.inner.r", "o.r"), "role", "lane", "column"]),
    ("copy_write_contract_1966", 7, 35, 0, [("On each pass", "On exit"), ("*alias", "*other"), "row"]),
    ("mut_ref_to_ref_write_end_904", 7, 28, 0, [("e.len()", "other.len()"), "column", "lane"]),
    ("mut_ref_to_ref_write_end_904", 7, 28, 1, [("to e", "to q"), "no-lane", "row"]),
    ("store_through_ref_arrows_1353", 5, 7, 0, [("*dst", "*other"), "role", "hidden"]),
])
