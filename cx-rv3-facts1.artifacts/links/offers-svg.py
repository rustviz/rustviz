from svg_replays import run

st = "constructor_provenance_st2"
fields = "struct_literal_moves_1143"
nested = "combos/expr_nested_match_partial_consume"
run([
    (st, 9, 10, 0, [("String in o", "String in other"), ("value moved from", "value copied from"),
                    "hidden", "column", "lane", "role", "row"]),
    (st, 9, 10, 1, [("moved from s", "moved from k"), "hidden", "column"]),
    (st, 9, 64, 3, [("Option", "Result"), ("nest.0", "nest.1")]),
    ("mut_ref_param_into_holder_1289", 5, 2, 2, [
        ("You can’t use", "You can use", "Unusable.", "Usable."), "row"]),
    ("rv3_value_origins", 17, 26, 0, [("p.right", "p.left"), "column", "lane"]),
    ("rv3_value_origins", 17, 26, 1, [("body in", "tag in"), "role"]),
    ("rv3_value_origins", 17, 90, 0, [("first field", "second field"), "hidden", "role", "row", "column", "lane"]),
    ("rv3_value_origins", 17, 90, 2, [("second field", "first field")]),
    ("drop_exit_sites_1904", 8, 32, 2, [("drop’s argument", "pop’s argument")]),
    (fields, 20, 1, 0, [("field name", "field other")]),
    (fields, 21, 5, 0, [("push", "insert"), "hidden"]),
    (fields, 27, 4, 0, [("p8.name", "p8.other"), "role"]),
    (fields, 32, 1, 0, [("Some value", "None value")]),
    ("combos/option_box_let_else_pop_and_reinit", 10, 9, 0, [("field top", "field next"), "row"]),
    (nested, 11, 38, 0, [("first field", "second field")]),
    (nested, 11, 38, 1, [("second field", "first field"), ("both tests match Pair", "both tests match Left")]),
])
