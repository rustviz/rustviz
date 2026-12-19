"""Mutate anonymous receipts, caller endpoints and closure frames."""
from svg_replays import run

run([
    ("aggregate_hold_end_1941", 3, 0, 0, [("immutable reference", "mutable reference"),
                                          ("binds no name", "binds this name"),
                                          "column", "source", "row", "lane", "role", "hidden"]),
    ("aggregate_hold_end_1941", 23, 6, 1, [("parameter 1", "parameter 2"), "hidden", "row"]),
    ("alias_d_other", 3, 13, 0, [("mutable reference", "immutable reference"), "column"]),
    ("folded_join_1966", 3, 0, 0, [("a value", "an immutable reference"),
                                    "source", "destination", "row", "lane", "hidden"]),
    ("param_ref_binding_own", 8, 1, 0, [("parameter 1", "parameter 2", "Parameter 1", "Parameter 2"), "role"]),
    ("unbound_param_drop_1243", 6, 0, 0, [("a value", "a reference"), "hidden"], 10),
    ("unbound_param_drop_1243", 6, 1, 0, [("parameter 2", "parameter 1", "Parameter 2", "Parameter 1"),
                                           "hidden"], 21),
    ("unbound_param_drop_1243", 7, 5, 0, [("binds no name", "binds this name"), "column"]),
    ("approx_closure_body_133", 7, 1, 0, [("passed to map", "passed to filter"), "role", "hidden"]),
    ("rv3_issues/1691_move_and_named_closure", 4, 3, 1, [("never uses", "uses"), "row", "lane"]),
    ("issue_1909_review_closure", 8, 1, 0, [("line 20", "line 21"), "source"]),
    ("rv3_closure_review", 12, 1, 0, [("argument 1", "argument 2"), "hidden"]),
])
