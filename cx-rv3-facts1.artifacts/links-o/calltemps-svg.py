"""Edit result labels, origin glyphs, the receiving dot and the end."""
from svg_replays import run

run([
    ("cn1_census_producers", 9, 1, 0, [("make’s result", "other’s result"), "column", "row", "hidden", "lane"]),
    ("cn1_census_producers", 9, 1, 1, [("immutable", "mutable"), "column", "role", "hidden"]),
    ("cn1_census_producers", 9, 1, 2, [("make", "fake"), "destination", "role", "lane", "hidden"]),
    ("borrow_call_result_no_drop_1155", 12, 6, 0, [
        ("compute’s", "make’s"), ("m receives", "r receives", "for m", "for r"), "hidden", "column", "lane"]),
    ("ref_to_call_temp_1209", 5, 6, 0, [("as_str", "as_ref"), "row", "role"]),
    ("extended_temp_projection_1165", 11, 112, 0, [("field age", "field name"), "hidden", "role"]),
    ("rv3_facts_review_1833", 55, 12, 0, [("first field", "second field"), ("black_box", "see"), "column", "row"]),
    ("borrow_call_result_no_drop_1155", 12, 326, 0, [("println!", "print!"), ("for pa", "for p"), "role", "hidden"]),
    ("borrow_call_result_no_drop_1155", 12, 384, 0, [("next", "iter"), "lane", "row"]),
    ("let_temp_dropped_at_panic", 3, 20, 0, [("In the else branch, ", "In the then arm, "), "hidden", "lane"]),
])
