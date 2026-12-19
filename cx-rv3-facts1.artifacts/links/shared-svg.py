from svg_replays import run

run([
    ("shapes/cr_p27_big15", 3, 320, 0, [("both paths", "one path"), ("for r6", "for r7"),
                                             "hidden", "lane", "column", "role", "row"]),
    ("shapes/cr_p27_big15", 3, 310, 0, [("len returns", "push returns", "from len", "from push")]),
    ("shapes/cr_p27_big15", 3, 330, 0, [("push_str", "insert"), ("slice", "value")]),
    ("combos/overwrite_variable_while_borrowed_fails_until_nll_end", 3, 16, 0,
     [("of s", "of r"), ("both paths", "one path")]),
    ("assert_macro_args_817", 3, 244, 0, [("r2", "r1")]),
    ("lifetime_inside_arg_1084", 9, 7, 0, [("is_empty", "len"), ("*names", "names")]),
])
