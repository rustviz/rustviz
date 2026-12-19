"""The numbered slot, member, enclosing call, variant and visible endpoints."""
from svg_replays import run

a = "fx1_intu10_followups"
b = "rv3_facts_review_1850"
c = "combos/enum_guard_before_range_arm"
d = "combos/refcell_option_box_take_avoids_double_borrow"
e = "control_flow_try_1607"
f = "rv3_issues/1639_try_box_deref"
run([
    (a, 30, 0, 0, [("element 0", "element 1"), "hidden", "source"]),
    (a, 30, 5, 0, [("element 1", "element 0"), "lane", "row"]),
    (a, 30, 15, 0, [("element 2", "element 1"), "role", "column"]),
    (a, 30, 20, 0, [("slice_through_box", "tuple_through_box"), ("String::new", "String::from"), "row"]),
    (a, 30, 31, 0, [("second field", "first field"), "lane", "hidden"]),
    (a, 30, 33, 0, [("Box::new’s argument", "Some payload"), "column"]),
    (a, 30, 41, 0, [("field left", "field right"), "source", "role"]),
    (a, 30, 50, 0, [("field right", "field left"), "hidden", "row"]),
    (b, 23, 13, 0, [("field s", "field t"), ("boxed_fields", "other"), "column", "role"]),
    (c, 11, 5, 0, [("Points", "Forfeit"), ("classify", "other"), "lane", "destination"]),
    (d, 5, 3, 0, [("Some(", "None("), ("Box::new", "Box::try_new"), "destination", "hidden"]),
    (e, 6, 1, 0, [("Continue", "Break"), "source", "row", "column"]),
    (f, 3, 2, 0, [("Err(", "Ok("), ("String::new", "make"), "role", "hidden"]),
])
