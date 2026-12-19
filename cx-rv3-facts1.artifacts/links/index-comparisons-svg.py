from svg_replays import run

projection = "known_bugs/projected_receiver_loans_1898"
values = "vec_element_evaluation_1682"
field = "p4_iterator_storage"
named = "holder_occupancy_q_occ"
access = ("borrows", "copies", "borrow of", "copy of")
kind = ("immutably for", "mutably for", "Immutable borrow of", "Mutable borrow of")
side = ("left side", "right side")
opposite = ("right side", "left side")
# The call glyph contributes the receiver phrase to the combined hover
# on the dot. Change those bytes on the glyph and test attachment on
# the dot separately.
run([
    (projection, 3, 29, (0, [163]), [kind, ("v[0]", "v[1]")], 163),
    (projection, 3, 31, 0, ["row", "column"]),
    (projection, 3, 119, (0, [161]), [access, ("refs[0]", "refs[2]")], 161),
    (projection, 3, 119, 0, ["role"]),
    (projection, 6, 111, (0, [168]), [access, ("out[0]", "out[1]")], 168),
    (projection, 6, 111, 0, ["lane"]),
    (projection, 7, 42, (0, [172]), [kind], 172),
    (projection, 7, 42, 0, ["hidden"]),
    (field, 28, 62, (0, [148]), [access, ("wrapped.0[0]", "wrapped.1[0]")], 148),
    (field, 28, 61, 1, [side, ("reborrow", "copy"), "hidden"]),
    (named, 5, 61, (0, [123]), [kind, ("refs[0]", "refs[1]")], 123),
    (named, 5, 61, 0, ["column"]),
    (values, 3, 28, (0, [40]), [access, ("values[0]", "values[2]")], 40),
    (values, 3, 28, 0, ["role"]),
    (values, 3, 178, (0, [38]), [kind, ("counts[0]", "counts[2]")], 38),
    (values, 3, 178, 0, ["hidden"]),
    (values, 3, 177, 1, [opposite, ("assert_eq!", "assert_ne!"), "row"]),
])
