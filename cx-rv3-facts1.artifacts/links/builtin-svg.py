"""Damage both styles, the conditional branch and array attachment in SVG."""
from svg_replays import run

array = "array_elem_mut_ref_1319"
run([
    (array, 4, 15, 0, [("value behind the indexed element", "indexed element"), ("until", "after"),
                        "role", "column", "row", "lane", "hidden"]),
    (array, 5, 0, 0, [("push", "pop"), "hidden"]),
    (array, 6, 17, 1, [("takes", "different"), ("indexed element", "first field"), "column"]),
    (array, 8, 13, 0, [("len", "push"), "role", "row", "hidden"]),
    (array, 9, 21, 0, [("c is true", "c is false"), "lane"]),
    (array, 11, 17, 1, [("ends", "begins"), "column"]),
    ("array_moved_mut_params_one_end_1337", 5, 33, 0, [("f is true", "f is false"), "row"]),
    ("array_of_mut_refs_1330", 5, 30, 0, [("of k", "of r"), "role", "column"]),
    ("p4_direct_holders", 22, 46, 1, [("read", "save"), "hidden", "lane", "column", "role", "row"]),
    ("p4_direct_holders", 22, 62, 0, [("value behind the indexed element", "indexed element")]),
    ("take_array_ref_arg", 3, 7, 1, [("len", "pop"), "hidden"]),
])
