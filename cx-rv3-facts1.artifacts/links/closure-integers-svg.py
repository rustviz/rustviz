"""Keep the integer read on the right closure parameter and use."""
from svg_replays import run

a = "boxed_closure_borrow_1104"
b = "closure_field_capture_through_ref_1093"
c = "field_value_borrow_find_closure_1100"
d = "boxed_closure_drop_1107"
e = "rv3_issues/1734_boxed_closure_captures_deref_of_ref"
run([
    (a, 11, 3, 0, [("*x", "**x"), ("copies", "moves", "Copy", "Move"), "column", "row"]),
    (a, 11, 2, 0, [("immutable", "mutable"), ("last direct", "first direct", "Last direct", "First direct"), "role"]),
    (a, 13, 11, 0, [("*x", "*y"), "lane", "hidden"]),
    (a, 19, 10, 0, [("in *x", "in x", "from *x", "from x"), "row"]),
    (d, 7, 11, 0, [("*x", "x"), "role", "column"]),
    (c, 11, 3, 0, [("**x", "*x"), ("**x", "**other"), "column", "hidden"]),
    (c, 11, 2, 0, [("copies", "copies twice", "Copy", "Copy twice"), "row", "lane"]),
    (b, 11, 13, 0, [("usize", "i32"), ("return value", "local"), "column", "row"]),
    (b, 11, 12, 0, [("*x", "*y"), "role", "hidden"]),
    (e, 7, 11, 0, [("*x", "x"), ("immutable", "mutable"), "role", "lane"]),
])
