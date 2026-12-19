from svg_replays import run

alias = "aggregate_alias_1657"
branched = "aggregate_operand_loans_1657"
run([
    (alias, 5, 12, 0, [("Some variant", "None variant"), ("first field", "second field"),
                       "row", "lane", "hidden", "column", "role"]),
    (alias, 5, 10, 1, [("borrow of x", "borrow of y", "x borrowed", "y borrowed"), "column", "role"]),
    (alias, 13, 14, 0, [("Case payload", "Other payload"), ("*a", "*b")]),
    (alias, 13, 12, 1, [("*b", "*a"), "lane", "row", "hidden"]),
    ("aggregate_reborrow_1657", 10, 9, 1, [
        ("from original", "from other"), ("You can’t use", "You can use", "Unusable.", "Usable.")]),
    (branched, 18, 28, 0, [("L26", "L25"), ("flag is true", "flag is false"), "lane"]),
    (branched, 18, 47, 0, [("else branch", "then arm"), ("second field", "third field")]),
    ("holder_tuple_literal_1459", 6, 12, 3, [("requires mut on k", "requires mut on h"), "hidden", "role"]),
    ("rv3_call_holders", 13, 10, 0, [("second field", "third field"), "column", "row"]),
    ("known_bugs/1750_mixed_arm_holder", 3, 13, 0, [("cond is true", "cond is false"), "hidden", "row"]),
])
