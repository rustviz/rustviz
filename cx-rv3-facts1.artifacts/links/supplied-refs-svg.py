from svg_replays import run

it = "aggregate_iterator_controls_agg7"
mut = "for_moved_mut_binding_1511"
nested = "cursor_for_list_iter_2023"
pair = "rv3_issues/1797_aggregate_arg"
push = "known_bugs/1823_shared_ref_of_mut_kinds"
zero = ("element 0", "element 1")
one = ("element 1", "element 0")
first = ("first field", "second field")
second = ("second field", "first field")
supply = ("provides", "loses", "supplies", "lacks")
kind = ("immutable reference", "mutable reference")
start = ("starts here", "ends here", "borrowed", "returned")
reborrow = ("for a reborrow", "for a copy")
run([
    (it, 16, 7, 0, [start, zero, supply, "row"]),
    (it, 16, 18, 1, [kind, ("second", "third"), "role"]),
    (it, 16, 17, 0, [supply, zero, "hidden"]),
    (it, 16, 17, 2, [supply, one, "column"]),
    (it, 16, 21, 3, [reborrow, one, "lane"]),
    (it, 16, 181, 0, [("After both iterators run out", "On each pass"), first, "hidden"]),
    (it, 16, 184, 1, [reborrow, ("iterable", "argument"), "column"]),
    (mut, 8, 4, 0, [start, ("requires mut", "needs no mut"), zero, "row"]),
    (mut, 8, 11, 1, [reborrow, ("mutable reference", "immutable reference"), "role"]),
    (mut, 8, 13, 2, [one, supply, "hidden"]),
    (nested, 14, 10, 0, [("*head", "head"), ("Some value", "None value"), "column"]),
    (nested, 14, 16, 1, [("field next", "field prev"), supply, "row"]),
    (nested, 14, 18, 1, [kind, ("iterable", "receiver"), "hidden"]),
    (pair, 6, 20, 0, [zero, ("xs in pick", "ys in pick"), "column"]),
    (pair, 6, 21, 1, [kind, reborrow, "lane"]),
    (pair, 6, 22, 2, [one, ("pick", "choose"), "row"]),
    (push, 5, 35, 1, [first, ("push", "pop"), "role"]),
    (push, 5, 36, 1, [second, kind, "hidden"]),
    ("rv3_issues/1790_filtered_b", 3, 4, 0, [("filter", "map"), ("Some", "None"), "role"]),
    ("rv3_v2_reference_contents", 14, 37, 1, [second, ("pair in component", "value in component"), "row"]),
    ("rv3_write_targets", 11, 32, 1, [("incoming", "outgoing"), reborrow, "column"]),
    ("combos/nested_box_holding_ref_struct_dropck_lifetime", 10, 14, 0, [("Box::new", "Vec::new"), first, "row"]),
    ("aggregate_operand_loans_1657", 31, 36, 1, [second, supply, "hidden"]),
])
