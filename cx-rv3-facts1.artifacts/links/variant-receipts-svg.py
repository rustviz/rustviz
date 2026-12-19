"""A preparation, selected case, receipt and explicit extraction are distinct claims."""
from svg_replays import run

some = "ctor_scrutinee_807"
chain = "edition2024/ctor_let_chain_949"
refs = "iflet_call_value_borrow_row_1548"
let = "issue_1909_sibling_move"
mut = "mut_ref_moved_into_result_1128"
run([
    ("anonymous_copy_source", 3, 3, 0, [("Some arm", "None arm"), "row", "role"]),
    (some, 10, 0, 1, [("assignment to c", "assignment to d", "temporary for c", "temporary for d"),
                       "hidden", "column"]),
    (some, 10, 1, 2, [("String::from", "String::new"), "row"]),
    (some, 10, 8, 3, [("String in a temporary", "tuple in a temporary"), "source"]),
    (some, 14, 3, 4, [("Ok part", "Err part"), "hidden"]),
    (chain, 3, 3, 2, [("temporary", "different binding"), "lane"]),
    (chain, 5, 5, 0, [("c is true", "c is false"), ("matching Some", "matching None"), "hidden"]),
    (chain, 5, 6, 1, [("c is true", "c is false"), "no-lane", "column"]),
    (chain, 5, 12, 3, [("moved from k", "moved from z"), "row"]),
    (refs, 5, 12, 1, [("result of id", "result of other"), "source", "hidden"]),
    (refs, 5, 147, 0, [("immutable reference", "mutable reference"), "role"]),
    (refs, 6, 25, 2, [("result of id", "result of id2"), "row"]),
    (refs, 7, 29, 2, [("result of trim", "result of split"), "lane"]),
    (let, 3, 27, 2, [("L9", "L7"), "column", "row"]),
    (let, 4, 21, 0, [("Rust matches Some", "Rust matches None"), "hidden"]),
    (mut, 11, 4, 1, [("can’t use", "can use", "Unusable", "Usable"), "source"]),
    (mut, 11, 8, 3, [("moved from r3", "moved from r2"), "hidden"]),
    (mut, 11, 14, 4, [("Some part", "None part"), "column"]),
    ("rv3_m0_value_identity", 11, 22, 0, [("Ok arm", "Err arm"), "role"]),
    ("unbound_temporary", 6, 69, 1, [("result of make", "result of other"), "row"]),
])
