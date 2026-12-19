"""Move a real shared-column dot, corrupt one style, or change the selected declaration."""
from svg_replays import run

push = "same_name_bindings_1400"
pushed = ("until the call returns", "until the arm ends", "until return", "until the arm ends")
scope = ("goes out of scope", "stays in scope", "leaves scope", "stays in scope")
before = ("borrows", "ignores")
finish = ("ends", "continues")
other = ("after another ends", "before another ends")
branch = ("In the Some arm", "In the None arm")
repeat = "edition2024/if_let_chain_reused_name"
item = "for_over_iterator_var"
last = ("direct use", "indirect use")
run([
    # The call contributes the receipt to the merged dot hover. Edit
    # its own text and also challenge the physical dot separately.
    (repeat, 3, 7, (0, [98]), [branch, before, ("borrows a", "borrows b"), "row", "column"], 98),
    (repeat, 3, 7, 0, ["hidden"], 98),
    (repeat, 3, 7, 0, [branch, "column", "lane", "row", "hidden"]),
    (repeat, 3, 97, 0, [("matching Some", "matching None"), finish, "column", "role"]),
    ("for_iterator_drop", 3, 74, 0, [("On each pass", "On each return"), finish, "lane", "hidden"]),
    (item, 3, 125, 1, [last, other, "role", "column", "row"]),
    (item, 3, 176, 0, [scope, other, "row", "hidden"]),
    ("typed_loan_holders", 15, 11, 1, [last, ("in holder", "in other"), "role", "row"]),
    ("combos/nested_match_guard_before_range_inner", 3, 57, (0, [39]),
     [("boost is true", "boost is false"), ("10,", "11,"), before, "lane"], 39),
    (push, 3, 38, 0, [pushed, branch, ("*e", "*z"), "role", "lane", "column", "row", "hidden"]),
    (push, 5, 57, 0, [scope, branch, "column", "lane", "row"]),
    (push, 6, 84, 0, [("None then Some", "Some then None"), pushed, "lane", "hidden"]),
    (push, 6, 88, 1, [pushed, "column", "row"]),
])
