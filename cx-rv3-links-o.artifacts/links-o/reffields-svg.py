"""Damage either field caption or the arrow and recipient that go together."""
from svg_replays import run

run([
    ("field_read_through_ref", 19, 1, 0, [("self.label", "self.name"), "hidden", "column", "lane", "row"]),
    ("field_mut_borrow_through_ref", 11, 65, 0, [
        ("r.inner.v", "r.other.v"), ("mutable", "immutable"), "column", "role", "hidden", "row"]),
    ("p4_direct_holders", 23, 25, 0, [("pair.0", "pair.1"), "hidden", "column"]),
    ("p4_reference_segments", 16, 8, 0, [("flag is true", "flag is false"), "lane", "row", "hidden"]),
    ("return_reborrow_tail_784", 12, 12, 0, [("0 arm", "8 arm"), "lane", "role"]),
    ("field_read_through_ref", 22, 3, 0, [("p.name", "p.other"), "source", "destination", "hidden"]),
    ("field_read_through_ref", 22, 3, 1, [("immutable", "mutable"), "role", "column", "row", "lane"]),
    ("p4_reference_segments", 13, 14, 0, [("r.left", "r.right"), "source", "destination", "lane"]),
    ("p4_reference_segments", 13, 14, 1, [("mutable", "immutable"), "column", "role", "hidden"]),
    # Some dots contribute the ending to a combined hover. Edit the
    # physical call glyph which contributes the beginning in those cases.
    ("field_read_through_ref", 22, 64, (0, [181]), [("in look", "in other")], 181),
    ("field_read_through_ref", 22, 64, 0, ["row", "role", "hidden", "column"]),
    ("two_field_borrow_through_ref_1080", 14, 9, 0, [
        ("b in pick", "a in pick"), ("self.other", "self.items"), "column", "lane", "hidden"], 316),
    ("known_bugs/1823_shared_ref_of_mut_siblings", 18, 155, (0, [707]), [("push", "len")], 707),
    ("known_bugs/1823_shared_ref_of_mut_siblings", 18, 155, 0, ["column", "lane"]),
    ("combos/reborrow_two_phase_disjoint_vec_push", 7, 5, (0, [24]), [
        ("conversion", "result"), ("p.b", "p.a")], 24),
    ("combos/reborrow_two_phase_disjoint_vec_push", 7, 5, 0, ["column", "role", "row", "hidden"]),
])
