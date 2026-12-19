"""Alter path, effect and pointer marks on real guard and let-else panels."""
from svg_replays import run

chain = "edition2024/chain_multiline_split_1291"
swap = "rv3_1957_shared_payload_swap"
run([
    ("edition2024/progen_1906_1127_46_invalid_state", 6, 68, 0, [
        ("When Rust matches None, ", "Rust matches None at runtime, so "),
        ("created for m", "created for r"), "role", "lane", "row", "column", "hidden"]),
    ("struct_update_after_return_1530", 13, 24, 0, [
        ("matches None", "matches Some"), ("of s", "of t"), "row", "lane", "hidden"]),
    (chain, 5, 17, 0, [("matches Some", "matches None"), ("for r4", "for r"), ("bump", "other"),
                         "role", "row", "column", "lane", "hidden"]),
    (chain, 8, 28, 0, [("b is false", "b is true"), ("matching Some", "matching None"), "row", "lane"]),
    (chain, 12, 21, 0, [("of c", "of r"), ("matches Some", "matches None"), "hidden", "lane", "role"]),
    ("edition2024/opaque_fork_end_1884", 10, 38, 0, [("for r", "for wr"), ("take", "give"),
                                                       "column", "role", "hidden"]),
    ("edition2024/progen_1906_edge_holders", 5, 15, 0, [
        ("matches None", "matches Some"), ("mutable", "immutable"), "lane", "row", "column", "hidden"]),
    ("known_bugs/1626_repoint_return_let_else", 3, 16, 0, [
        ("created for r", "created for x"), ("of a", "of b"), ("matches None", "matches Some"),
        "role", "column", "lane", "row", "hidden"]),
    ("ref_pattern_whole_880", 4, 123, 0, [("for ro", "for q"), ("immutable", "mutable"),
                                            "hidden", "lane", "column"]),
    ("edition2024/rv3_1955_06", 11, 20, 0, [
        ("Some arm", "None arm"), ("of o", "of x"), "role", "lane", "row", "hidden"]),
    ("geometry_1907/rv3_1907_1127_10_arrow_along_leg", 3, 31, 0, [
        ("matching Some", "matching None"), ("x4.len()", "x2.len()"), "row", "lane", "hidden"]),
    ("geometry_1907/rv3_1907_1127_27_arrow_along_leg", 3, 27, 0, [
        ("created for m", "created for n"), ("x2.len()", "x1.len()"), "column", "role", "hidden"]),
    (swap, 16, 19, 0, [("matches Y", "matches X"), ("requires mut", "none"), "column", "lane", "hidden"]),
    (swap, 16, 32, 1, [("matches Y", "matches Z"), ("swap", "other"), "column", "role", "row"]),
    (swap, 16, 51, 0, [("matches X", "matches Y"), ("right", "left"), "row", "role", "hidden"]),
    (swap, 16, 58, 1, [("matches X", "matches Z"), ("swap", "other"), "lane", "column", "hidden"]),
])
