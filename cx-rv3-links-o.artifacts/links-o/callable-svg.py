"""Disturb the Fn/FnMut call trigger and the distinct capture-end dot."""
from svg_replays import run

field = "shapes/cxrt1_p07_generic_closure_field"
run([
    ("bkfix3_review", 24, 1, 0, [("FnMut", "Fn"), ("mutable", "immutable"), "column", "lane", "role", "hidden"]),
    ("boxed_closure_borrow_1104", 10, 18, 0, [("Fn call", "FnMut call"), "row", "lane", "role"]),
    ("boxed_closure_drop_1107", 8, 20, 0, [("immutable", "mutable"), "hidden", "column"]),
    ("closure_mutex_795", 4, 1, 0, [("*f", "f"), "row", "role"]),
    ("closure_field_call", 11, 8, 0, [("w.f", "w.g"), "hidden", "role"]),
    ("closure_field_call", 11, 15, 0, [("w.f", "w.g"), ("ends", "begins"), "row", "hidden", "lane"]),
    (field, 6, 7, 0, [("requires mut", "forbids mut"), ("task.run", "task.other"), "row", "column"]),
    (field, 6, 34, 0, [("task.run", "task.other"), "role", "column"]),
    ("shapes/v13b_f17_fnmut_counter", 3, 24, 0, [("each pass", "first pass"), "column", "lane"]),
    ("closure_capture_through_ref", 3, 14, 0, [("*r", "r"), ("unique", "shared"), "column", "lane", "role"]),
    ("known_bugs/1627_closure_unique_capture", 5, 13, 0, [("of r", "of *r"), "row", "hidden"]),
    ("rtfix1_rt03_closure_unique_immutable_capture", 3, 18, 0, [
        ("true", "false"), ("add_bang", "other"), "no-lane", "lane", "role"]),
    ("combos/closure_created_inside_let_chain_borrows_first_binding", 3, 23, 0, [
        ("both tests", "some tests"), ("ends", "continues"), "hidden", "column"]),
])
