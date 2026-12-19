from svg_replays import run

simple = "box_dyn"
closure = "boxed_closure_borrow_1104"
name = "rv3_issues/1704_fnonce_field_and_arg_reassign"
generic = "rv3_issues/1635_transitive_outlives"
literal = "rv3_issues/1790_boxed_fresh_value_b"
cast = ("boxed trait object", "boxed slice")
call = ("result of Box::new", "result of Box::pin")
hold = ("holds a Box", "holds a String")
tail = ("return value", "second argument")
run([
    (simple, 4, 1, 0, [call, cast, "column"]),
    (simple, 4, 4, 0, [hold, ("for b.", "for a."), "hidden"]),
    (closure, 16, 8, 0, [hold, cast, "lane"]),
    (name, 5, 18, 0, [("for g.", "for f."), hold, "row"]),
    (name, 5, 25, 0, [("for f.", "for g."), call, "role"]),
    ("shapes/cr_p25_box_dyn", 3, 3, 0, [call, "hidden"]),
    (closure, 3, 3, 0, [call, tail, "role"]),
    (closure, 3, 5, 0, [cast, "column"]),
    (generic, 3, 6, 0, [cast, call, "row"]),
    (literal, 4, 1, 0, [call, tail, "hidden"]),
    (literal, 4, 2, 0, [cast, "lane"]),
])
