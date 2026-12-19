"""Damage the product component, its recipient, or the exact loan-end clause."""
from svg_replays import run

typed = ("immutable", "mutable")
first = ("first field", "second field")
other = ("element 0", "element 1")
finish = ("ends", "starts")
run([
    ("let_literal_call_temp_1376", 11, 4, 0, [first, "hidden", "role", "column", "lane"]),
    ("let_literal_fresh_elements", 4, 40, 0, [other, "role", "row", "column"]),
    ("let_pattern_literal_unbound_moves", 6, 58, 1, [typed, "lane", "hidden", "role", "row"]),
    ("let_pattern_literal_unbound_moves", 6, 112, 0, [
        ("field name", "field age"), "column", "hidden", "row"]),
    ("let_pattern_literal_temp_scopes", 3, 131, 0, [
        ("second field", "first field"), "hidden", "lane", "role"]),
    ("field_moves_with_struct_1283", 11, 71, 0, [finish, ("created for r", "created for q"), "row", "role"]),
    ("let_literal_fresh_elements", 4, 125, 1, [other, "lane", "column", "hidden"]),
    ("let_pattern_literal_temp_scopes", 3, 189, 0, [
        ("temporary tuple", "temporary array"), "lane", "column", "role", "hidden"]),
    ("let_pattern_literal_unbound_moves", 6, 390, 0, [
        ("field name", "field age"), finish, "row", "column", "lane"]),
    ("rv3_mf2_staging_occurrences", 17, 43, 0, [("as_ptr", "other"), "lane", "role", "hidden"]),
])
