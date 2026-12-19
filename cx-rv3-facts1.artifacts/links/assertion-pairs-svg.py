"""Read both sides in real panels with repeated and shadowed names."""
from svg_replays import run

a = "identity_by_mir_local"
b = "rv3_mf2_staging_occurrences"
run([
    (a, 9, 33, 0, [("in result", "in slot", "from result", "from slot"), "column", "role"]),
    (a, 9, 27, 1, [("left operand", "right operand"), ("first field", "second field"), "lane"]),
    (a, 9, 35, 3, [("copy of slot", "copy of result"), "row", "hidden"]),
    (a, 9, 125, 1, [("copy of result", "copy of slot"), "hidden", "role"]),
    (a, 9, 122, 2, [("immutable reference", "value", "from slot", "from result"), "column"]),
    (a, 9, 127, 3, [("second field", "first field"), "lane", "row"]),
    (b, 18, 71, 0, [("in pf", "in pg", "from pf", "from pg"), "column", "role"]),
    (b, 18, 74, 1, [("right operand", "left operand"), "row", "hidden"]),
    (b, 18, 76, 3, [("assert_eq!", "assert_ne!"), "lane"]),
    (b, 18, 205, 1, [("first field", "second field"), "column", "hidden"]),
    (b, 18, 204, 2, [("in pk", "in ph", "from pk", "from ph"), "lane", "row"]),
    (b, 18, 207, 3, [("copy of pk", "copy of ph"), "role", "column"]),
])
