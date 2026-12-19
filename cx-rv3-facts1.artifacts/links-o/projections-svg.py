"""Damage each physical endpoint, the actual named projection and its condition."""
from svg_replays import run

run([
    ("borrow_stored_through_local_ref", 11, 15, 0, [
        ("o.inner", "o.n"), ("requires mut on o", "requires mut on ri"),
        "source", "destination", "hidden", "role", "row", "lane"]),
    ("borrow_stored_through_local_ref", 11, 15, 1, [
        ("mutable reference", "immutable reference"), "hidden", "column", "role", "row", "lane"]),
    ("or_pattern_nested_ref", 3, 19, 0, [("t.1.0", "t.1.1"), "source", "destination", "row"]),
    ("arm_ref_binding_value_1327", 4, 15, 0, [
        ("Some arm", "None arm"), ("String in o2", "String in t2"), "hidden", "lane"]),
    ("arm_ref_binding_value_1327", 4, 15, 1, [("Some arm", "None arm"), "row", "lane", "column"]),
    ("arm_ref_binding_passed_on_1327", 4, 15, 0, [("*o2", "o2"), "source", "hidden"]),
    ("match_guard_temporary_1167", 5, 5, 0, [("Some arm", "None arm"), "destination", "lane"]),
    ("match_guard_temporary_1167", 5, 5, 1, [("immutable reference", "mutable reference"), "hidden"]),
    ("combos/enum_try_op_after_partial_move", 10, 6, 0, [("second field", "first field"), "source", "hidden"]),
    ("combos/disjoint_slice_split_at_mut_vs_indexing", 3, 3, 0, [("[0]", "[1]"), "source", "row"]),
    ("combos/slice_pat_at_rest_mut_split", 3, 18, 0, [("2+ elements", "3+ elements"), "lane", "hidden"]),
    ("crfix2_slice_from_end", 3, 20, 0, [("last element", "first element"), "source", "row", "hidden"]),
])
