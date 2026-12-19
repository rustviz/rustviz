"""Change the scope or receiver on the outer dot, then replay both bodies."""
from svg_replays import run

a = "closure_field_call"
b = "closure_return_move"
c = "combos/closure_arg_evaluated_before_two_phase_activation"
d = "combos/closure_created_inside_let_chain_borrows_first_binding"
e = "loan_returned_in_one_arm_1417"
f = "unreachable_return_after_break_1935"
run([
    (a, 8, 2, 0, [("moved", "returned"), ("You", "They", "Unusable", "Usable"), "role", "row"]),
    (a, 10, 8, 0, [("len", "capacity"), ("Inside", "Before"), "column", "hidden"]),
    (b, 3, 2, 0, [("moved", "copied"), "lane", "column"]),
    (b, 5, 5, 0, [("ends", "continues"), ("captured s", "captured b"), "hidden"]),
    (b, 6, 4, 0, [("label", "other"), ("moved", "copied"), "row", "role"]),
    (b, 8, 21, 0, [("len", "get"), ("label", "n"), "column", "lane"]),
    (c, 4, 7, 0, [("captured v", "captured u"), ("len", "get"), "row", "role"]),
    (d, 4, 6, 0, [("Inside", "Before"), ("len", "get"), "column", "lane"]),
    (e, 4, 7, 0, [("*b", "b"), ("len", "get"), "row", "hidden"]),
    (f, 7, 4, 0, [("captured", "outer"), ("Inside", "Outside"), "role", "column"]),
])
