from svg_replays import run

agg = "aggregate_operand_loans_1657"
other = "combos/let_else_with_try_op_inside_else_block"
both = "combos/try_op_unwraps_option_box_moving_heap_ownership"
run([
    (agg, 26, 6, 1, [("a copy of gate", "a copy of r"),
                     ("This copies the value in gate", "This moves gate", "Copy from gate", "Move from gate"),
                     "hidden", "row", "lane"]),
    (other, 3, 7, 1, [("moved from fallback", "moved from fb"), ("None arm", "Some arm"), "column"]),
    (agg, 26, 13, 2, [("? succeeds", "? fails"), ("success value from ?", "error value from ?"), "role"]),
    ("rv3_direct_value_flow", 10, 8, 2, [("location empty", "location full"), "hidden"]),
    ("control_flow_try_1607", 5, 9, 2, [("success payload", "error payload"), "lane"]),
    (other, 3, 12, 3, [("to fb", "to z"), ("matching None", "matching Some"), "column"]),
    ("combos/reborrow_survives_try_op_early_return", 3, 10, 2, [("mutable reference", "immutable reference"), "row"]),
    ("borrow_through_aggregate_1340", 45, 114, 2, [("immutable reference", "mutable reference"), "hidden"]),
    (both, 3, 31, 2, [("two ? operations succeed", "one ? operation succeeds"), "role"]),
    (both, 3, 38, 2, [("next fails", "next succeeds"), ("moved from b", "moved from a"), "lane"]),
    (other, 3, 16, 2, [("? fails", "? succeeds"), "row"]),
    ("try_moves_operand", 3, 17, 2, [("result is Err", "result is Ok"),
                                    ("returns an error", "returns a success", "returns Err", "returns Ok")]),
    (agg, 26, 26, 2, [("returns None", "returns Some"), "hidden"]),
    ("try_two_operands_on_a_line", 3, 41, 2, [("moved from b", "moved from a"), ("next fails", "next succeeds"), "column"]),
])
