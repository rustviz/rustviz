"""Edit the subscript arrow, the borrowing glyph and each selected copy."""
from svg_replays import run

outer = "combos/labeled_loop_borrow_released_on_break_outer"
mutable = "combos/nll_conditional_return_of_borrow_works_via_re_index"
loops = "fubatch1_loop_exit_lines"
ref = "borrow_elem_vec_of_refs_894"
shelf = "holder_borrows_1094"
holders = "struct_field_holder_1088"
known = "known_bugs/1823_shared_ref_of_mut_siblings"
returned = "return_element_copy"
expr = ("names[i]", "names[j]")
step = ("words[i]", "words[j]")
which = ("shelf.items", "shelf.other")
out = ("return value", "caller slot")
index = ("v[0]", "v[1]")
run([
    (ref, 4, 21, 0, [expr, "source", "destination"]),
    (ref, 4, 22, 0, ["hidden", "row", "lane"]),
    (ref, 4, 22, (0, [71]), [expr, "role"], 71),
    (outer, 3, 39, 0, [("each pass", "exit"), "lane"]),
    (mutable, 3, 49, 0, [("Some", "None"), ("v[pos]", "v[i]"), "row"]),
    ("combos/two_phase_compound_assign_index_in_loop", 3, 59, 0, [("nums[i]", "nums[j]"), "role"]),
    (loops, 3, 49, 0, [step, ("each pass", "exit")]),
    (loops, 3, 25, 0, ["source", "destination", "hidden"]),
    (loops, 4, 24, 0, [step, "role"]),
    ("return_elem_reborrow", 6, 7, 0, [("g[i]", "g[j]"), "lane"]),
    ("rv3_1969_review", 6, 10, 0, [("q[i]", "q[j]"), "source"]),
    (shelf, 10, 29, 0, [("items[0]", "items[1]"), "row"]),
    (shelf, 10, 31, 0, ["role", "hidden"]),
    (shelf, 10, 30, 1, [which, "column"]),
    (shelf, 10, 34, 2, [which, "source", "destination"]),
    (shelf, 10, 35, 2, [("first", "last"), "lane"]),
    (holders, 19, 117, 1, [which, "row"]),
    (holders, 19, 251, 0, [("other.items", "shelf.items"), "hidden"]),
    (holders, 19, 256, 2, [("other.items", "shelf.items"), "role"]),
    ("p4_indexed_review", 32, 73, 0, [which, "hidden"]),
    (known, 9, 7, 0, [index, "column"]),
    (known, 9, 9, 1, [out, index, "lane"]),
    ("lender_via_trait_or_ref_1089", 8, 10, 1, [("self[0]", "self[1]"), "role"]),
    (returned, 11, 7, 0, [index, "hidden"]),
    (returned, 11, 9, 1, [out, index, "row"]),
    ("lifetime_inside_arg_1084", 9, 28, 1, [("false", "true"), ("names[0]", "names[1]")]),
])
