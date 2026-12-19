"""Change one style of the actual paired exits. Re-open the viewer for
every panel. Require the exact mark and changed style to be diagnosed."""
from svg_edits import run, change


def pair(f, mark, subject, drop):
    issue = "paired scope end"
    change(f, mark, issue, "on both paths", "on this path")
    change(f, mark, issue, subject + " goes", "other goes")
    change(f, mark, issue, "goes out of scope", "leaves scope")
    if drop:
        change(f, mark, issue, "dropped.", "retained.")
    else:
        change(f, mark, issue, "paths.", "paths. Resource dropped.")


pair("edition2024/closure_keeps_param_borrow_1419", "x@b3_p0@L11:dot:owner_go_out_of_scope", "x", True)
pair("edition2024/let_chain_join_before_if_1460", "x3@L23:dot:owner_go_out_of_scope", "x3", True)
pair("edition2024/rv3_1955_13", "x@L18:dot:ref_go_out_of_scope", "x", False)
for old, new in [("is true,", "is false,"), ("is false,", "is true,"),
                 ("is_empty()", "is_closed()"), ("dropped.", "retained."),
                 ("line goes out", "other goes out"), ("On each pass where", "When")]:
    change("loop_value_returned_1171", "line@L15:dot:owner_go_out_of_scope",
           "loop scope outcome", old, new)
run()
