from svg_replays import run

run([
    ("approx_element_ref_689", 3, 7, 0, [("element 0", "element 1"), "row", "role", "hidden", "lane", "column"]),
    ("approx_element_ref_689", 3, 7, 1, [("slots[0]", "slots[1]"), ("mutable reference", "immutable reference")]),
    ("array_of_mut_refs_1330", 6, 16, 0, [("moved from a", "moved from b"), "hidden"]),
    ("array_of_mut_refs_1330", 6, 17, 1, [("k[1]", "k[0]"), "column"]),
    ("known_bugs/1732_stored_loan_kinds", 10, 15, 0, [("copy of r", "copy of other"), "lane"]),
    ("approx_loop_nested_853", 3, 21, 0, [("grid[0]", "grid[1]"), ("vec!", "format!"), "row"]),
    ("approx_element_ref_689", 3, 62, 0, [("Box::new", "Box::pin"), "column"]),
    ("arm_local_lender_outer_holder_1498", 7, 22, 0, [("as_str", "as_mut_str"), "role"]),
    ("for_destructure_1390", 6, 332, 0, [("nest[0].0.1", "nest[0].1"), ("nest[0].1", "nest[0].0")]),
    ("literal_holds_refs_1433", 3, 87, 0, [("first field", "second field"), "lane"]),
    ("literal_holds_refs_1433", 3, 87, 1, [("shared[0].1", "shared[0].0")]),
    ("read_through_element_ref", 6, 36, 0, [("field r", "field q"), "hidden"]),
    ("struct_literal_moves_1143", 24, 8, 2, [("v5[0].name", "v5[0].other"), "row"]),
    ("edition2024/progen_1906_1127_17_oracle_moved", 8, 81, 1,
     [("o.is_some() is true", "o.is_some() is false"), "role"]),
])
