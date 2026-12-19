from svg_replays import run

lenders = "aggregate_hold_end_1941"
arms = "arm_binding_value_1327"
test = "coerced_reborrow_end_1369"
run([
    (lenders, 14, 16, 0, [("flag is true", "flag is false"), ("created for rb", "created for ra"),
                          "hidden", "row", "role", "column", "lane"]),
    (lenders, 14, 18, 0, [("else branch", "then branch"), ("borrow of a", "borrow of b"), "row", "lane"]),
    ("borrow_ends_at_condition_exit_1525", 9, 50, 0, [("x3.is_empty()", "x4.is_empty()"), "lane"]),
    ("holder_tuple_literal_1459", 6, 15, 0, [("None arm", "Some arm"), "hidden", "lane"]),
    (arms, 9, 26, 0, [("Some then None", "None then Some")]),
    (arms, 8, 13, 0, [("continues for Some", "continues for None"), ("for None", "for Some"), "column", "row"]),
    (test, 11, 10, 0, [("ends when b is true", "ends when b is false"),
                      ("continues when b is false", "continues when b is true"), "hidden"]),
    (test, 11, 12, 0, [("ends when b is false", "ends when b is true"), "lane"]),
    ("adapter_loops_on_mut_1066", 8, 80, 0, [("self.a", "self.b"), ("After the loop", "Before the loop"),
                                            "role", "row", "column"]),
    ("alias_d_repeat", 9, 26, 0, [("created for x", "created for y")]),
])
