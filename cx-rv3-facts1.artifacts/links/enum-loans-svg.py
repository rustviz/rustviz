"""The constant glyph must account for the second component independently."""
from svg_replays import run

a = "rv3_call_holder_review"
b = "rv3_call_holders"
c = "typed_loan_holders"
run([
    (a, 19, 15, 0, [("Data", "Other"), ("1 arm", "2 arm"), "source", "role"]),
    (a, 19, 18, 1, [("*b", "*a"), ("1 arm", "2 arm"), "row"]),
    (a, 29, 20, 0, [("Right", "Left"), ("else branch", "first branch"), "lane"]),
    (a, 29, 21, 1, [("Right", "Other"), "column"]),
    (b, 11, 19, 0, [("first field", "last field"), "source"]),
    (b, 11, 18, 1, [("Right", "Other"), "hidden"]),
    (b, 11, 20, 2, [("constant", "loan"), ("second field", "first field"), "role"]),
    (b, 11, 21, 2, [("Right", "Left"), ("1 arm", "0 arm"), "hidden"]),
    (c, 17, 20, 0, [("left is true", "left is false"), "column"]),
    (c, 17, 19, 1, [("1 field", "2 fields"), "lane"]),
    (c, 17, 19, 2, [("*seed", "*other"), ("Left payload", "Right payload"), "row"]),
    (c, 17, 34, 0, [("else branch", "first branch"), "hidden"]),
    (c, 17, 33, 2, [("Right payload", "Other payload"), "role"]),
])
