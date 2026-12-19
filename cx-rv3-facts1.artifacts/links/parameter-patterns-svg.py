"""Signature, pattern input and exact subfield edits on the displayed marks."""
from svg_replays import run

run([
    ("p4_reference_segments", 17, 0, 0, [("slot", "spare"), ("mutable reference", "immutable reference"),
                                        "column", "row", "lane", "role", "hidden"]),
    ("nfix1_neon_p03_callee_name", 5, 5, 0, [("key receives", "val receives"), "hidden"], 138),
    ("approx_async_135", 3, 0, 0, [("s receives", "t receives"), "source", "destination", "hidden"]),
    ("param_patterns", 6, 0, 0, [("argument 1", "argument 2"), "row"]),
    ("param_patterns", 6, 2, 0, [("first field", "second field"), "hidden", "column"]),
    ("param_patterns", 6, 4, 0, [("Copy", "Move"), "role"]),
    ("param_patterns", 7, 4, 0, [("field 0 behind", "field 1 behind"), "column"]),
    ("param_patterns", 8, 5, 1, [("Last direct use", "Another direct use"), "lane", "row"]),
    ("param_ref_binding_own", 11, 22, 0, [("argument 2", "argument 1"), "hidden"]),
    ("pattern_fixes_1169_1181_1177", 22, 2, 0, [("inner.n", "inner.m"), "row", "column"]),
    ("pattern_fixes_1169_1181_1177", 23, 0, 0, [("comes from the caller", "comes from another argument"), "lane"]),
    ("shapes/cr_n17_slice_rest", 4, 2, 0, [("element 2", "element 1"), "hidden"]),
    ("shapes/cr_n17_slice_rest", 6, 4, 0, [("1..3", "1..4"), "role", "hidden"]),
])
