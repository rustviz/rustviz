"""The call supplies the input sentence and the arrow carries the result."""
from svg_replays import run

a = "return_elem_reborrow"
b = "nfix1_returned_signature_region"
c = "return_reborrow_tail_784"
d = "fn_ret_ref_mut"
run([
    (a, 3, 5, 1, [("[0]", "[1]"), ("*v", "*w"), "role", "hidden"]),
    (a, 3, 14, 2, [("into v", "into w"), "source", "row"]),
    (a, 7, 21, 0, [("direct use", "later use"), "role", "column"]),
    (a, 7, 21, 1, [("[n]", "[0]"), ("*w", "*v"), "row", "lane"]),
    (a, 7, 27, 2, [("mutable", "immutable"), "destination", "hidden"]),
    (b, 12, 2, 0, ["role", "row", "hidden"]),
    (b, 12, 7, 1, [("*self.part", "*self.other"), ("[1..]", "[2..]"), "lane", "column"]),
    (b, 12, 6, 2, [("*self.part", "self.part"), "source", "role"]),
    (b, 12, 12, 2, [("immutable", "mutable"), "destination", "row"]),
    (c, 8, 2, 0, ["lane", "column", "hidden"]),
    (c, 8, 6, 1, [("self.v", "self.s"), ("[0]", "[2]"), "row", "role"]),
    (c, 8, 5, 2, [("self.v", "self.s"), "destination", "source"]),
    (c, 8, 10, 2, [("immutable", "mutable"), "row", "hidden"]),
    (d, 3, 5, 1, [("[0]", "[1]"), "column", "row"]),
    (d, 3, 14, 2, [("into v", "into w"), "role", "source"]),
])
