from svg_replays import run

three = "edition2024/assignment_replacements_p4"
nested = "tuple_scrutinee_nested"
alternatives = "or_pattern_tuple_scrutinee_nested"
optional = "iflet_tuple_pattern"
outer = ("second field of a temporary", "first field of a temporary")
inner = ("first field of the second", "second field of the second")
loss = ("can’t use the whole temporary", "can still use the whole temporary")
run([
    ("ctor_let_950", 14, 9, 0, [("first field of the first", "first field of the second"), "row"]),
    (three, 13, 10, 0, [("first field", "second field"), "role"]),
    (three, 13, 13, 0, [("second field", "third field"), "column"]),
    (three, 13, 14, 0, [("third field", "first field"), "hidden"]),
    ("edition2024/scrutinee_temp_taken_chain_1367", 4, 17, 0, [("true", "false"), "destination"]),
    (optional, 3, 23, 0, [("both tests", "neither test"), ("String in", "first field of"), "source"]),
    (optional, 3, 24, 1, [("second field", "first field"), "no-lane"]),
    ("match_tuple_literal_moves", 3, 24, 0, [outer, "hidden"]),
    (alternatives, 3, 23, 0, [inner, outer, "destination"]),
    (alternatives, 4, 26, 1, [loss, "lane"]),
    ("rv3_call_result_projections", 9, 203, 0, [outer, "role"]),
    ("scrutinee_temp_taken_1367", 9, 13, 1, [loss, "no-lane"]),
    ("tuple_scrutinee_call_temp_942", 4, 149, 0, [("Some", "None"), "row"]),
    (nested, 3, 21, 0, [inner, (" to x.", " to p."), "role"]),
    (nested, 3, 22, 1, [("second field", "first field"), "hidden"]),
    (nested, 4, 26, 0, [inner, ("Some", "None"), "source"]),
    (nested, 4, 27, 1, [("String in", "value beside"), "no-lane"]),
    (nested, 4, 8, 0, [inner, outer, "source", "destination"]),
    (nested, 4, 9, 1, [inner, "column"]),
    (nested, 4, 11, 2, [outer, "row"]),
    (nested, 4, 12, 3, [outer, "role"]),
    (nested, 4, 19, 0, [inner, "hidden"]),
    (nested, 5, 21, 0, [outer, "lane"]),
    ("tuple_scrutinee_part_columns", 7, 19, 0, [inner, "destination"]),
    ("tuple_scrutinee_var_field_977", 7, 161, 1, [loss, "no-lane"]),
    ("value_not_resource_1163", 17, 18, 0, [("first field of the first", "second field of the first"), "row"]),
])
