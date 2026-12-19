"""Require an issue at the edited inner use, including the edited style."""
from svg_edits import B, rb, read, run, change, add, jobs
import sys
import re

rb.args.combos = B.parent / "dirs/task/ref/combos/programs"
rb.args.generated = B / "generated"


def transfer(stem, mark, *tests):
    for before, after in tests:
        change(stem, mark, "capture transfer", before, after)


group = sys.argv[3] if len(sys.argv) > 3 else "both"
if group == "repeated":
    # The viewer lends the circle's sentences to the bare use element
    # sharing its centre. A changed clause must fail in both positions.
    stem = "generated/seed97001_002622"
    transfer(stem, "s2@L34:dot:static_lend+static_reacquire+move+branch_join+closure_body_move",
             ("to the return value", "to len"), ("on return", "at the join"))
    run()
    for label, _, mark, issue, style in jobs:
        drawing = read(label,stem)
        assert any(x["mark"] == "s2@L34:call:pass_by_static_reference" and x["issue"] == issue
                   and x["style"] == style and x["reached"] for x in drawing.issues), drawing.issues
        print(label, "also rejected on the call", style)
    sys.exit(0)
if group in ("both", "fields"):
    transfer("combos/ed2024_move_closure_copy_field_leaves_noncopy_sibling", "rec@L8:dot:duplicate",
             ("rec.tag", "rec.body"), ("copy from", "move from"))
    stem = "rv3_issues/1762_ref_valued_field_borrows"
    mark = "h@b8_p1.s@L8:dot:static_lend+closure_body_copy"
    transfer(stem, mark, ("h.s to", "h.t to"))
    def reference(tag):
        return re.sub(r'\bdata-tooltip-text="[^"]*"', lambda x: x[0].replace(
            "the immutable reference in ", "the mutable reference in "), tag)
    add(stem, mark, "capture occurrence", reference, 0)
    if group == "fields":
        run()
        sys.exit(0)
if group != "names":
    v = "clos1_capture_events"
    call = "v@L20:dot:closure_body_move"
    end = "v@L22:dot:capture_drop#occ-5-148"
    transfer(v, call, ("to drop.", "to len."), ("move from", "copy from"),
             ("the captured v", "the captured w"), ("Inside the closure, ", ""))
    transfer(v, end, ("on return.", "on entry."), ("captured v", "captured s"))
    change(v, call, "capture occurrence", "move from the captured v to drop.", "")
    change(v, call, "capture occurrence", "to drop.",
           "to drop. Inside the closure, move from the captured v to drop.")
    transfer("closure_whole_struct_capture", "p@L9:dot:move+closure_body_move",
             ("x in show", "y in show"), ("x in show", "show"), ("x in show", "x in hide"))
    transfer("shapes/v13_s45_closure_returns_local", "seed@L7:dot:read#occ-4-105",
             ("copy from", "move from"), ("to push", "to drop"))
    transfer("book/c13_02_fnonce_move_return", "s@L3:dot:move+closure_body_move",
             ("to the return value", "to drop"), ("on return", "when called"))
    transfer("rv3_closure_review", "held@b24_p1@L73:dot:closure_body_move",
             ("return_it is true", "return_it is false"), ("return_it is true", "another is true"),
             ("in the else branch, ", ""), ("in the else branch", "in the then branch"),
             ("to value in onward", "to the return value"), ("to the return value", "to value in onward"))
if group != "transfers":
    for file, dot, old, new in [
            ("shadow_closure_fate", "u₂@L7:dot:move+closure_body_move", "u₂", "u"),
            ("shadow_matrix_closures", "m₂@L24:dot:move+closure_body_borrow", "m₂", "m"),
            ("shadow_matrix_closures", "h₂@L53:dot:move+closure_body_borrow", "h₂", "h"),
            ("shadow_matrix_closures", "b@b9_p0@L31:dot:static_lend+closure_body_borrow", "b", "b₂")]:
        change(file, dot, "capture name", "the captured " + old, "the captured " + new)
run()
