"""Break the transfer, branch, reborrow, method glyph or paired arrow."""
from svg_replays import run

a = "branch_call_ref_method"
b = "edition2024/progen_1906_1127_01_copied_parameter"
c = "edition2024/progen_1906_1127_45_event_on_dead_column"
d = "edition2024/progen_1906_1127_47_invalid_state"
e = "geometry_1907/rv3_1907_1127_19_arrow_along_leg"
h = "return_call_reborrow"
run([
    (a, 3, 33, 0, [("first", "last"), ("len", "capacity"), "role", "hidden"]),
    (a, 3, 36, 0, [("unwrap", "expect"), "source", "row"]),
    (a, 3, 37, 0, ["lane", "destination"]),
    (b, 6, 212, 0, [("true", "false"), ("last", "first"), "row", "role"]),
    (b, 6, 217, 1, [("r2", "r3"), "destination", "hidden"]),
    (c, 5, 102, 0, [("unwrap", "expect"), "source", "hidden"]),
    (c, 5, 106, 1, [("reborrow", "move"), "lane", "role"]),
    (d, 5, 33, 0, [("first", "last"), "destination", "lane"]),
    (d, 5, 37, 1, [("unwrap", "get"), "hidden", "role"]),
    (e, 3, 73, 0, [("s2", "s3"), "row", "lane"]),
    (h, 4, 9, 0, [("unwrap", "copied"), "role", "hidden"]),
    (h, 4, 12, 1, [("return value", "receiver"), "row", "role"]),
])
