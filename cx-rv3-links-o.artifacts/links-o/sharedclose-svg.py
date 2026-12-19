"""Change the common close or the distinguishing text on the live pointer."""
from svg_replays import run

run([
    ("edition2024/chain_assign_then_move_603", 4, 35, 0, [("a ", "other "), "hidden", "lane", "column", "role"]),
    ("edition2024/chain_multiline_split_1291", 7, 85, 0, [("scope", "loop"), "row", "column", "role"]),
    ("edition2024/value_not_resource_chain_1163", 4, 67, 0, [("x ", "other "), "row", "lane", "hidden"]),
    ("rv3_issues/1686_e_nested_let_chains_body", 3, 116, 0, [("x2 ", "x "), "row", "column", "hidden"]),
    ("edition2024/rv3_1935_11", 3, 38, 1, [("false", "true"), ("matching Some", "matching None"), "role", "lane"]),
    ("geometry_1907/rv3_1907_2711_23_arrow_along_leg", 5, 58, 0, [("scope", "loop"), "row", "hidden", "lane"]),
    ("branch_destructure_lenders_1405", 6, 443, 1, [
        ("matches None", "matches Some"), ("return at L31", "return at L32"), "row", "role", "column"]),
    ("branch_destructure_lenders_1405", 6, 456, 0, [("scope", "loop"), "hidden", "lane", "row"]),
    ("edition2024/progen_1968_6607_conditional_shared_end_before_move", 4, 147, 1, [
        ("x.len()", "y.len()"), ("return at L11", "return at L12"), "hidden", "row", "column"]),
    ("edition2024/rv3_1955_09", 7, 100, 1, [("matches None", "matches Some"), "lane", "column", "role"]),
])
