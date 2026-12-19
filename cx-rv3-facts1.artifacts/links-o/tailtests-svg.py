"""The chosen test, candidate binding, formatting borrow and exit must agree."""
from svg_replays import run

A = "edition2024/chain_assigns_call_ref_1068"
B = "edition2024/chain_block_if_1287"
run([
    (B, 4, 27, 0, [("a &amp;gt; 3", "a &amp;gt; 2"), ("matching Some", "matching None"), "row", "column", "lane", "hidden"]),
    (B, 4, 28, 0, [("is false", "is true"), ("scope", "loop"), "role", "hidden"]),
    (A, 4, 107, 0, [("r.len()", "v.len()"), ("scope", "loop"), "hidden", "column"]),
    # The coincident call glyph supplies the loan start in the dot hover.
    (A, 4, 59, (0, [422]), [("immutably", "mutably"), ("matching Some", "matching None")], 422),
    (A, 4, 59, 0, ["hidden", "column", "row", "lane"]),
    (A, 4, 61, 0, [("last direct use", "next direct use"), "column", "lane", "hidden"]),
    (A, 4, 61, (1, [422]), [("immutably", "mutably")], 422),
    (A, 4, 97, 0, [("println!", "panic!"), ("ends", "continues"), "column", "lane", "row", "hidden"]),
    (A, 6, 93, 0, [("matching Some", "matching None"), "role", "hidden"]),
    ("edition2024/chain_assigns_mut_ref_603", 3, 34, 0, [("push", "pop"), ("mutable", "immutable"), "row", "hidden"]),
])
