from svg_replays import run

arr = "combos/enum_array_slice_pat_partial_consume"
run([
    (arr, 11, 0, 0, [("arr[0]", "arr[1]"), ("Word payload", "Other payload"), "column", "hidden", "lane"]),
    (arr, 11, 0, 1, [("arr[0]", "arr[1]"), "role", "row"]),
    (arr, 11, 10, 1, [("arr[3]", "arr[0]"), "column", "lane", "hidden"]),
    ("array_of_strings_drop", 4, 55, 0, [("again[0]", "again[1]"), "role", "row"]),
    ("slice_elem_moves_1285", 7, 1, 0, [("Some payload", "None payload"), ("opts[0]", "opts[1]"), "column"]),
    ("or_pattern_arms", 3, 1, 0, [("Ok payload", "Err payload"), ("Some payload", "None payload"), "lane"]),
    ("or_pattern_if_let_struct_different_places", 5, 4, 0,
     [("t.0", "t.1"), ("field n", "field q"), ("Some payload", "None payload"), "row", "column"]),
    ("or_pattern_let_reassign_holds", 6, 64, 0,
     [("String in p.a", "String in p.b"), ("holds an Option", "holds a Result"), "role", "column"]),
    ("rtfix1_rt16_method_option_mut_chain", 7, 1, 0, [("L14", "L12"), ("holder.item", "holder.other"), "row"]),
    ("pattern_struct_fields_scope", 10, 1, 0, [("field name", "field n"), "column", "hidden"]),
])
