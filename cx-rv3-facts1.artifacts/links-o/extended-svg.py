"""The arrow, temporary and receiving column have separate jobs."""
from svg_replays import run

name = "extended_temp_block_branch_1383"
run([
    (name, 3, 6, 0, [("When c is true", "When c is false"), "row", "lane", "column", "hidden"]),
    (name, 8, 13, 0, [("In the Some arm", "In the None arm"), ("L42", "L43", "for r", "for n"), "no-lane", "hidden"]),
    (name, 8, 13, 1, [("String::from", "String::new"), "destination", "hidden", "role"]),
    (name, 8, 13, 2, [("L42", "L41"), "column", "no-lane", "row"]),
    (name, 8, 58, 0, [("possible ", ""), ("created for r", "created for n"), "lane", "role", "hidden"]),
    ("branch_extended_temp_1397", 13, 47, 1, [("immutable", "mutable"), "no-lane", "column", "row"]),
    ("branch_extended_temp_1397", 16, 10, 0, [("d is true", "d is false"), "lane", "hidden"]),
    ("guard_arm_pairing_row_1441", 4, 31, 0, [("n &amp;gt; 0", "n &amp;lt; 0"), "no-lane", "hidden"]),
    ("combos/temp_ext_inside_struct_literal_ref_field", 6, 1, 0, [("String::from", "another"), "lane", "hidden"]),
    ("ext_temp_in_some_or_array_1357", 4, 14, 0, [("field name", "field age"), "column", "row"]),
    ("ext_temp_in_some_or_array_1357", 4, 143, 0, [
        ("field name", "field age"), ("println!", "dbg!"), "lane", "hidden", "row"]),
    ("ext_temp_in_some_or_array_1357", 4, 142, 2, [("String::from", "other"), "role", "destination"]),
])
