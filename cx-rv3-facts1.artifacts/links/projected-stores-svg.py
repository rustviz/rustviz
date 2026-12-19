from svg_replays import run

temp = "branch_extended_temp_1397"
box = "combos/disjoint_fields_through_nested_box_vs_custom_deref"
test = ("c is true", "c is false")
call = ("String::from", "String::new")
share = ("immutable", "mutable")
mut = ("mutable", "immutable")
run([
    (temp, 9, 7, 0, [test, call, share, "hidden"]),
    (temp, 9, 7, 1, [test, call, "destination"]),
    (temp, 9, 7, 2, [test, share, ("r now holds", "s now holds", "r gets", "s gets"), "column"]),
    (temp, 13, 6, 0, [test, share, "row", "no-lane"]),
    (temp, 13, 6, 1, [test, call, "role"]),
    ("field_mut_borrow_through_ref", 10, 36, 0, [("p.inner.v", "p.v"), mut, "row"]),
    ("field_read_through_ref", 19, 6, 0, [("self.label", "other.label"), share, "column"]),
    (box, 19, 2, 0, [("self.0", "self.1"), mut, "hidden", "role"]),
    (box, 20, 64, (0, [48]), [("p.b", "p.a"), ("conversion", "index")], 48),
    (box, 20, 64, 0, ["column", "lane"]),
    ("field_read_through_ref", 22, 67, (0, [181]), [("look", "see"), share], 181),
    ("field_read_through_ref", 22, 67, 0, ["hidden", "row"]),
    ("aggregate_operand_loans_1657", 23, 35, 0, [("of data", "of other"), share, "role", "hidden"]),
    ("array_elem_mut_ref_1319", 7, 14, 0, [("behind", "within"), mut, "column"]),
    ("aggregate_hold_end_1941", 12, 40, (0, [932]), [("read", "see"), ("copy.0", "copy.1")], 932),
    ("aggregate_hold_end_1941", 12, 40, 0, ["lane", "row"]),
    ("known_bugs/1632_extend_field_loan", 11, 16, 0, [("p2.0", "p2.1"), mut, "row", "hidden"]),
])
