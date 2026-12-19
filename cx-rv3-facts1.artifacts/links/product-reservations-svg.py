"""Reservation and activation, then an actual payload or call argument."""
from svg_replays import run

pair = "aggregate_operand_loans_1657"
block = "assign_block_reborrow_1486"
parameter = "borrow_wording_review_1909"
closure = "closure_call_mutref_var"
item = "rtfix1_rt18_iter_mut_break_keep_ref"
invocation = "rv3_call_relationships"
field = "rv3_issues/1706_reborrow_stored_in_holder"
run([
    (pair, 24, 4, 0, [("*r", "r"), "row", "hidden", "column"]),
    (pair, 24, 0, 1, [("takes effect", "ends", "during construction", "after construction"), "row", "role"]),
    (block, 5, 11, 0, [("*r3", "*r2"), "hidden", "lane"]),
    (block, 5, 19, 1, [("payload of y", "payload of other"), "row", "column"]),
    (parameter, 31, 0, 0, [("new value needs", "old value needs"), "hidden", "column"]),
    (parameter, 31, 8, 1, [("takes effect", "ends", "during construction", "after construction"), "lane"]),
    (parameter, 31, 11, 2, [("(*out)", "(*other)"), "column", "role"]),
    (closure, 3, 7, 0, [("*ru", "*rv"), "row", "lane"]),
    (closure, 3, 11, 1, [("argument 1", "argument 2"), "hidden"]),
    (closure, 3, 8, 3, [("when g returns", "when h returns", "return from g", "return from h"), "column"]),
    (closure, 3, 0, 4, ["role", "row", "hidden", "column"]),
    (item, 3, 78, 0, [("starts_with", "ends_with"), "no-lane", "lane", "hidden"]),
    (item, 3, 83, 1, [("Some payload", "None payload"), "no-lane", "row", "column"]),
    (invocation, 15, 5, 0, [("*slot", "*other"), "hidden", "row"]),
    (invocation, 15, 8, 1, [("argument 1", "argument 2"), "lane"]),
    (invocation, 15, 0, 2, [("takes effect", "ends", "during construction", "after construction"), "column"]),
    (invocation, 15, 6, 7, ["role", "row", "hidden", "column"]),
    (field, 6, 3, 0, [("*r", "r"), "row", "role", "hidden"]),
    (field, 6, 11, 2, [("h.r", "h.s"), "lane", "column"]),
])
