from svg_replays import run

pair = "rc_inside_drop_1629"
node = "box_list_while_let_2018"
run([
    (pair, 12, 0, 0, [("String::new", "String::from"), ("Rc::new", "Box::new"), "column", "row", "lane"]),
    (pair, 12, 3, 0, [("moves to", "goes to", "Move from", "Copy from"), "role", "hidden"]),
    ("box_contents_move_pattern", 4, 0, 0, [("Box::new", "Box::leak"), "column", "lane"]),
    (node, 6, 0, 0, [("field val", "field next"), ("String::from", "String::new"), "hidden", "row"]),
    (node, 6, 2, 0, [("Node", "Other"), "column", "role"]),
    ("rv3_table_titles_1848", 13, 0, 0, [("field x", "field y"), "column", "lane"]),
    ("combos/or_pat_slice_pat_partial_array_move", 5, 2, 0,
     [("element 1", "element 0"), ("Some value", "None value"), ("arr in", "xs in"), "row", "role"]),
    ("combos/guard_on_or_pattern_runs_per_alt", 4, 1, 0, [("first field", "second field"), "hidden"]),
    ("stored_borrow_derived_holder_1015", 19, 49, 0, [("copied", "cloned"), "column"]),
    ("unbound_param_drop_1243", 9, 18, 0, [("argument 1", "argument 2"), "row"]),
])
