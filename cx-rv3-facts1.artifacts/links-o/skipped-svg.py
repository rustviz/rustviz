"""Mutate the skipped component, move, retained subset and branch selection."""
from svg_replays import run

part = ("field a", "field b")
skip = ("skips", "drops", "skipping", "including")
rest = ("remaining initialized fields", "absent fields", "Initialized fields", "Absent fields")
run([
    ("temporary_field_moved_out", 13, 3, 0, [skip, part, "role", "row", "column"]),
    ("temporary_field_moved_out", 13, 151, 1, [("moved out", "copied"), "lane", "hidden", "column"]),
    ("combos/rest_pat_on_temp_drops_skipped_before_stmt", 13, 19, 0, [rest, "row", "role", "hidden"]),
    ("combos/struct_update_from_temp_drops_overridden_field_at_semicolon", 13, 6, 1, [
        ("Move from", "Copy from"), "lane", "column", "role"]),
    ("temporary_let_else_update_matched_field", 28, 690, 0, [
        ("field tag", "field name"), "lane", "row", "hidden"]),
    ("temporary_let_else_update_matched_field", 28, 90, 1, [
        ("matching Ok", "matching Err"), ("make_p", "other"), "role", "hidden", "column"]),
    ("scrutinee_literal_temps_954", 11, 315, 0, [
        ("matches None", "matches Some"), "lane", "row", "hidden"]),
    ("scrutinee_literal_temps_954", 11, 135, 0, [
        ("matches Some", "matches None"), skip, "column", "lane", "role"]),
    ("tuple_scrutinee_call_field_1350", 7, 284, 1, [
        ("make_q", "make_p"), ("moved out", "copied"), "column", "row", "lane"]),
    ("tuple_scrutinee_field_bind_976", 7, 90, 0, [
        ("matches Some", "matches None"), ("field name", "field tag"), "row", "role", "hidden"]),
])
