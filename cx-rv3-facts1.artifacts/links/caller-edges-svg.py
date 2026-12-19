"""Branch entry, parameter identity and tested conditions on real dots."""
from svg_replays import run

run([
    ("p4_reference_segments", 34, 8, 0, [("right", "left"), ("flag is true", "flag is false"),
                                         "column", "row", "lane", "role", "hidden"]),
    ("p4_reference_segments", 34, 11, 0, [("else branch", "then branch"), "lane", "hidden"]),
    ("rv3_issues/1693_returned_first_mut", 3, 17, 0, [("d is true", "d is false"), "row", "lane"]),
    ("rv3_issues/1693_returned_first_mut", 3, 18, 0, [("c is true", "c is false"), "hidden"]),
    ("arm_ref_binding_passed_on_1327", 4, 6, 0, [("None arm", "Some arm"), "role", "column"]),
    ("edition2024/rv3_1969_00272", 7, 348, 0, [("None arm", "Some arm"), "row"]),
    ("edition2024/progen_1906_1127_17_oracle_moved", 8, 102, 0,
     [("o.is_some() is false", "o.is_some() is true"), "hidden"]),
    ("borrow_wording_review_1909", 43, 19, 0, [("n &amp;gt; 5", "n &amp;gt; 2"), "row"]),
    ("shapes/v13_s39_big150", 13, 72, 0, [("item.name == name", "item.name != name"), "hidden"]),
    ("rv3_call_relationships", 21, 4, 0, [("constant tests true", "constant tests false"), "lane"]),
    ("one_line_diamond_1306_1308_1309", 8, 4, 0, [("other than 0", "other than 1"), "role"]),
    ("one_line_diamond_1306_1308_1309", 14, 19, 0, [("d is false", "d is true"), "column"]),
])
