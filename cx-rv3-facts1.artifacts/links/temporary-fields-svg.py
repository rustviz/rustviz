"""Change the creating call, temporary, address and the actual destination."""
from svg_replays import run

a = "nested_ext_temp_field_1346"
b = "ext_temp_in_some_or_array_1357"
c = "branch_extended_temp_1397"
run([
    (a, 16, 22, 0, [("field name", "field age"), "row", "hidden"]),
    (a, 16, 22, 1, [("make_user", "other"), "destination", "role"]),
    (a, 16, 22, 2, [("field name", "field age"), "column", "hidden"]),
    (a, 16, 54, 2, [("mutable", "immutable"), "row", "lane"]),
    (a, 16, 77, 0, [("immutable", "mutable"), "role", "column"]),
    (a, 16, 80, 2, [("hh.h.r", "hh.r"), "hidden", "row"]),
    (b, 5, 13, 3, [("a[0]", "a[1]"), "column", "role"]),
    (b, 6, 3, 1, [("String::from", "String::new"), "row", "destination"]),
    (b, 6, 4, 3, [("Some payload of the Some", "Some"), "column", "hidden"]),
    (b, 6, 6, 0, [("String::from", "String::new"), "lane", "role"]),
    (b, 6, 14, 3, [("field name", "field age"), "row", "lane"]),
    (b, 11, 5, 0, [("mutable", "immutable"), "column", "hidden"]),
    (c, 13, 8, 0, [("is true", "is false"), "lane", "row"]),
    (c, 13, 8, 2, [("L71", "L70"), "hidden", "column"]),
    ("nested_extended_temporary", 8, 26, 2, [("t.0", "t.1"), "role", "lane"]),
    ("combos/temp_ext_inside_struct_literal_ref_field", 6, 8, 1,
     [("String::from", "String::new"), "destination", "hidden"]),
])
