"""Mutate the visible outcome independently of the actual branch lane."""
from svg_replays import run

match = "branch_legs_table_review_1866"
post = "p4_conditional_joins"
run([
    (match, 6, 8, 0, [("is false", "is true"), ("last direct", "first direct"), "lane", "column", "hidden"]),
    (match, 6, 11, 0, [("push", "len"), ("for z", "for r"), "no-lane", "row", "hidden", "role"]),
    # The second node, a coincident call glyph, provides the words at the dot.
    (match, 6, 15, (0, [394]), [("is true", "is false"), ("len", "other")], 394),
    (match, 6, 24, (0, [393]), [("is true", "is false"), ("println!", "print!")], 393),
    (match, 6, 24, 0, ["lane", "column", "row", "role"]),
    (match, 6, 59, 0, [("println!", "print!"), ("is true", "is false"), "hidden"]),
    ("field_write_through_ref_column", 11, 63, 0, [("flag", "other"), ("current", "first"), "row"]),
    ("branch_holder_1435", 6, 4, 0, [("is false", "is true"), ("immutable", "mutable"), "column", "hidden"]),
    (post, 11, 4, 0, [("kept", "other"), ("is false", "is true"), "source", "destination", "role"]),
    (post, 11, 4, 1, [("immutable", "mutable"), "column"]),
    (post, 11, 8, 0, [("scope", "view"), ("is false", "is true"), "lane"]),
    (post, 11, 9, 0, [("dropped", "kept"), "row", "hidden"]),
    ("exit_after_nested_reinit_1135", 6, 89, 0, [("c1 is false", "c2 is false"), "column"]),
    ("known_bugs/1796_dead_loan_maybe_repoint", 4, 24, 0, [("old value", "new value"), "role", "row"]),
    ("edition2024/let_chain_join_before_if_1460", 8, 38, 0, [
        ("only if it still holds a value", "on either path", "if initialized", "if uninitialized"), "lane"]),
])
