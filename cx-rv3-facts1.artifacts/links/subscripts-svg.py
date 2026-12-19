"""Select and edit each endpoint, read or assignment independently."""
from svg_replays import run

run([
    ("aggregate_hold_end_1941", 13, 38, 0, [("items", "other"), ("indexed element", "field"),
                                          "role", "lane", "source", "destination", "row", "hidden"]),
    ("aggregate_hold_end_1941", 13, 38, 1, [("immutable reference", "mutable reference"),
                                          "role", "column", "lane", "row", "hidden"]),
    ("p4_indexed_holders", 6, 49, 1, [("slots", "other")]),
    ("p4_indexed_review", 6, 67, 0, [("indexed element of the indexed element", "indexed element"), "hidden"]),
    ("p4_indexed_review", 17, 99, 1, [("*slice", "slice"), "column"]),
    ("index_copy_read", 3, 12, 0, [("*xs", "xs"), "source", "destination"]),
    ("index_copy_read", 4, 37, 1, [("indexed element of the indexed element", "indexed element")]),
    ("shapes/cxrt1_f3_index", 3, 21, 0, [("_n", "_m"), "row"]),
    ("index_assign", 5, 143, 0, [("grid", "other"), "lane", "row", "role", "hidden", "column"]),
    ("element_write_in_arm", 3, 67, 0, [("the _ arm", "the 1 arm"), "hidden"]),
    ("ref_cast_borrow_1175", 6, 25, 0, [("*sl", "sl"), "role", "column", "lane", "row", "hidden"]),
    ("rv3_iterator_item_1972", 3, 222, 0, [("both iterators", "three iterators"), "row"]),
    ("rv3_iterator_item_1972", 4, 283, 0, [("stop is true", "stop is false"), "lane"]),
    ("index_assign_through_ref", 3, 53, 1, [("copy of x", "copy of i"), ("*xs", "xs"),
                                             "row", "role", "lane", "column", "hidden"]),
    ("index_assign_through_ref", 3, 54, 0, [("from x", "from i"), ("each pass", "every exit"),
                                             "row", "role", "lane", "source", "destination", "hidden"]),
])
