from svg_replays import run

left = "destructure_assign_temporary_leftover"
fsm = "combos/fsm_destr_assign_drops_old_state"
branch = "edition2024/rv3_1969_00283"
nested = "head_boxed_in_comes_in_level_1499"
pair = "geometry_1907/rv3_1907_2711_31_arrow_along_leg"
first = ("first field", "second field")
second = ("second field", "first field")
a = ("field a", "field b")
b = ("field b", "field a")
call = ("make_pair", "take_pair")
action = ("assignment moves", "assignment copies", "Move ", "Copy ")
receive = ("receives", "loses", "Store ", "Ignore ")
lost = ("You can’t use", "You can use")
run([
    (left, 8, 3, 0, [first, receive, ("pair", "other"), "column"]),
    (left, 8, 4, 1, [first, ("moved out", "copied"), lost, "role"]),
    (left, 8, 6, 2, [action, ("to m.", "to n."), "hidden"]),
    (left, 8, 9, 0, [("the result of pair", "the result of make_w"), "row"]),
    (left, 8, 18, 0, [first, ("field pair", "field other"), "column"]),
    (left, 8, 19, 1, [("make_w", "make_v"), ("moved out", "copied"), lost]),
    (left, 8, 22, 2, [action, ("field pair", "field other"), "hidden"]),
    (left, 8, 25, 0, [receive, ("make_w", "make_v"), "row"]),
    (left, 8, 32, 0, [receive, first, "role"]),
    (left, 8, 32, 2, [receive, second, "hidden"]),
    (left, 8, 35, 3, [action, ("to n.", "to m."), "column"]),
    ("tuple_destructure_assign", 4, 61, 1, [first, action, "row"]),
    ("tuple_destructure_assign", 4, 71, 0, [receive, ("pair", "other"), "hidden"]),
    (fsm, 19, 7, 0, [first, receive, "row"]),
    (fsm, 19, 10, 1, [action, ("to state.", "to audit."), "role"]),
    (fsm, 19, 26, 3, [second, action, "hidden"]),
    (pair, 10, 30, 2, [b, call, "column"]),
    (pair, 10, 31, 1, [a, action, "role"]),
    (nested, 15, 36, 0, [("is false", "is true"), a, receive, "lane"]),
    (nested, 15, 37, 3, [("matching Some", "matching None"), b, "row"]),
    (branch, 15, 269, 0, [("flag is true", "flag is false"), call, a, "hidden"]),
    (branch, 15, 292, 3, [("s.len()", "s.capacity()"), action, b, "lane"]),
])
