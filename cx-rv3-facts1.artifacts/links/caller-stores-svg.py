from svg_replays import run

borrow = ("immutable", "mutable")
mut = ("mutable", "immutable")
receipt = ("return value", "next argument")
again = ("reborrow", "copy")
call = "call_reborrow_kinds"
guard = "join_after_early_exit"
opaque = "edition2024/opaque_fork_end_1884"
run([
    ("downgrade_through_call_1510", 6, 2, 0, [borrow, receipt, ("*s", "s"), "row", "source", "destination"]),
    ("known_bugs/1715_nested_downgrade", 3, 2, 0, [("*s", "*t"), "lane", "hidden"]),
    ("stored_inputs_1888", 3, 11, 0, [("flag is true", "flag is false"), receipt, "destination"]),
    ("borrow_wording_review_1909", 21, 15, 0, [("x₂", "x"), borrow, "source", "lane", "role"]),
    (guard, 8, 9, 0, [mut, (" 0,", " 5,"), "row", "hidden"]),
    (guard, 8, 21, 0, [("is false", "is true"), receipt, "role"]),
    (call, 4, 2, 0, [("*x", "*y"), again, "lane", "source", "hidden"]),
    (call, 4, 6, 0, [mut, again, "role", "destination", "row"]),
    (opaque, 7, 4, 0, [again, ("*b", "*a"), "hidden", "destination"]),
    (opaque, 7, 7, 0, [mut, "lane", "source", "row"]),
])
