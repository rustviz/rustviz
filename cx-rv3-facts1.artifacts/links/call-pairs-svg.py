from svg_replays import run

run([
    ("anonymous_fnparam", 3, 2, 0, [("five", "six"), ("z in inc", "w in inc"),
                                ("passed to", "moved into", "pass five", "move five"), "row", "destination"]),
    ("approx_async_135", 7, 7, 0, [("String::from", "String::new"), ("t in plain", "x in plain"),
                                  "source", "role", "hidden"]),
    ("combos/nested_box_never_copy_even_for_copy_inner", 5, 0, 0,
     [("another Box::new result", "another Rc::new result"), ("another ", ""), "lane", "destination"]),
    ("shapes/v13_s23_option_take_replace", 4, 22, 0, [("argument 2", "argument 1"), "source", "row"]),
    ("shapes/v13_s24_builder_by_value", 9, 6, 0, [("self in body", "arg in body"), "destination", "lane"]),
    ("known_bugs/1581_nested_shared_ends", 4, 18, 0, [("k == 0", "k == 1"), ("matching None", "matching Some")]),
    ("same_line_borrows_1529", 8, 44, 0, [("Some arm", "None arm"), ("In the Some arm, ", ""),
                                        ("mutable reference", "immutable reference", "move last_mut", "pass last_mut"),
                                        "lane", "hidden"]),
    ("known_bugs/1686_pattern_else_lender", 3, 46, 0, [("last", "first"),
                                                      ("passed to", "moved into", "pass last", "move last"), "role"]),
    ("call_arg_branch_value_1174", 6, 65, 0, [("d in wrap", "e in wrap"), "row", "destination"]),
])
