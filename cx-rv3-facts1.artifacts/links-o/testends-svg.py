"""Damage the exact incoming lane and conditional end in each view."""
from svg_replays import run

run([
    ("unused_arm_binding_move_1503", 3, 10, 0, [("Some arm", "None arm"), "hidden", "lane", "role", "row"]),
    ("nested_arm_lender_end_1418", 7, 28, 0, [
        ("c is true", "c is false"), ("matching Some", "matching None"), "lane", "column", "hidden"]),
    ("geometry_1907/rv3_1907_2711_20_arrow_along_leg", 4, 28, 0, [
        ("mutable", "immutable"), ("Some arm", "None arm"), "row", "role", "column"]),
    ("edition2024/progen_1906_2711_remaining_03", 3, 37, 0, [
        ("matching Some", "matching None"), "hidden", "row", "lane"]),
    ("edition2024/chain_assigns_mut_ref_603", 3, 23, 0, [("*r", "r"), ("len", "other"), "role", "lane"]),
    ("edition2024/chain_stores_borrow_1769", 5, 39, 0, [
        ("store_false", "other"), "column", "lane", "role", "row", "hidden"]),
    ("edition2024/if_let_chain_field_write", 5, 32, 0, [("r.name", "r.other"), "column", "role", "hidden"]),
    ("edition2024/if_let_chain_else_reads", 3, 33, 0, [
        ("contains", "len"), ("matching Some", "matching None"), "lane", "hidden", "row"]),
    ("rv3_closure_review", 7, 16, 0, [("matches Err", "matches Ok"), "column", "lane", "hidden"]),
    ("rv3_1954_inline_calls", 22, 29, 0, [("flag is true", "flag is false"), "row", "role", "hidden"]),
    ("rv3_1954_inline_calls", 10, 26, 0, [("of calls", "of f"), "column", "lane", "hidden"]),
])
