"""Read the exact Deref recipient, both grouped parameters and every condition."""
from svg_replays import run

branch = "fn_ret_ref_arg_lists"
ret = "return_reborrow_tail_784"
args = "struct_from_call_unread_field_1355"
run([
    (branch, 6, 20, 0, [("other.len()", "other.capacity()"), "row", "source"]),
    (branch, 6, 30, 0, [("else branch", "then branch"), "hidden"]),
    (branch, 9, 23, 0, [("self.s", "self.other"), "column"]),
    ("inherent_method_receivers", 22, 7, 0,
     [("reborrows self.name", "reborrows self.age"), "hidden", "lane"]),
    (ret, 10, 17, 1, [("c is true", "c is false"), "role"]),
    (ret, 12, 18, 2, [("0 arm", "1 arm"), ("to str", "to String"), "column"]),
    (ret, 17, 14, 1, [("self.s", "self.d"), "hidden"]),
    ("rtfix1_rt13_mut_self_returning_shared_ref", 7, 16, 0, [("self.value", "self.other"), "source"]),
    ("shapes/v13_s29_method_returns_field_ref", 7, 7, 0, [("Deref", "DerefMut"), "row"]),
    ("rv3_review_value_results", 5, 5, 0, [("immutably", "mutably", "Immutable", "Mutable"), "column"]),
    ("rv3_review_value_results", 5, 8, 1, [("dereferencing *s", "dereferencing *t"), "row", "source"]),
    ("nfix1_returned_signature_region", 19, 20, 0, [("is true", "is false"), "lane"]),
    ("nfix1_returned_signature_region", 19, 22, 1, [("is true", "is false"), "hidden"]),
    (args, 15, 10, 2, [("d in two", "c in two"), "source", "hidden"]),
    (args, 15, 10, 0, ["source", "row", "hidden"]),
    (args, 15, 29, 3, [("c in two", "d in two"), "column"]),
    (args, 15, 40, 2, [("through *s1", "through *s2"), "lane"]),
    (args, 15, 95, 1, [("x in first", "y in first"), "role"]),
    (args, 16, 10, 3, [("c in pair", "c in two"), "row"]),
    (args, 17, 10, 1, [("through *s1", "through *s2"), "hidden"]),
])
