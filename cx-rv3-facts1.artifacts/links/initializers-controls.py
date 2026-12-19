"""Naming a source is insufficient without the matching use and end of let."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_initializers import initializer, initializers


def trial(name, body, event, old, new, *, end=None):
    x = Trial(initializers, name, body, event)
    (i, n), hits, _ = x.claim
    b = x.b
    decl, l, k = initializer(b, i, n)
    for j, (pos, *_) in enumerate(hits):
        x.detach(j)
        m = x.d.marks[pos]
        x.reject([(x.d.marks, pos, replace(m, end=m.line + 1))], "mark extent")
        x.reject([(x.d.marks, pos, replace(m, role="line"))], "mark type")
        if j == 0:
            for side in (0, 1):
                labels = list(m.symbols)
                labels[side] = "wrong"
                x.reject([(x.d.marks, pos, replace(m, symbols=tuple(labels)))], "wrong arrow label")
        else:
            x.reject([(x.d.marks, pos, replace(m, endpoints=("missing", None)))], "wrong column handle")
    x.wording(old, new, 1)
    x.wording(" to " + b.root(k) + ".", " to wrong.", 0)
    if len(hits) == 3:
        word = "moved" if "moved" in x.d.marks[hits[2][0]].words[0] else "moves"
        x.wording(word, "stays", 2)
    x.reject([(x.d.hir, "use", [])], "lost HIR use")
    x.reject([(x.d.hir, "definition", [])], "lost definition")
    x.reject([(x.d.hir, "initializer", [])], "no HIR initializer")
    dest = x.d.marks[hits[1][0]].binding
    x.reject([(x.d.decls, dest, (0, 1, 1, 1))], "different declaration")
    x.reject([(b.v[l], "names", [])], "source not bound")
    x.reject([(b.v[k]["pattern"], "span", [0, 1])], "different pattern")
    x.reject([(b.v[k], "copy_type", not b.v[k]["copy_type"])], "destination copy type")
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "constant", True)
    x.change(i, "type", "i128")
    x.change(n, "place", dict(local=k, projection=[]))
    x.change(n, "ordinal", 1)
    x.change(n, "op", "Aggregate")
    x.change(n, "copy_type", not b.events[n]["copy_type"])
    x.change(n, "move_out", [] if b.events[n]["move_out"] else [0])
    if end:
        assert x.d.physical[end] == decl[9]
        x.reject([(x.d.physical, end, decl[9] - 1)], "different closing row")
        x.wording("on L" + str(end), "on L" + str(end-1), 1)
    return x


trial("arm_value_after_early_exit_1501", 3, 24, "a String moved", "a String copied", end=13)
trial("block_break_skips_move_1286", 12, 19, "a copy of y", "a copy of z", end=99)
trial("arm_binding_value_1327", 13, 7, "immutable reference", "mutable reference", end=65)
trial("arm_binding_value_1327", 8, 23, "moved from x3", "copied from x3")
ref = trial("arm_ref_handoff_1333", 4, 16, "mutable reference", "immutable reference")
ref.wording("In the Some arm", "In the None arm", 0)
copy = trial("aggregate_hold_end_1941", 21, 10, "a copy of ra", "a copy of rb")
copy.wording("When flag is true", "When flag is false", 1)
trial("cond_last_use_ends_borrow_1409", 9, 15, "value moved from s", "value moved from p")
both = trial("one_line_arm_overlap_1264", 3, 8, "value moved from h", "value moved from f")
both.wording("In the else branch", "When c is true", 0)
both.reject([(both.d.marks, 176, replace(both.d.marks[176], endpoints=both.d.marks[175].endpoints))],
            "same row other input")
again = trial("checked_only_join_1929", 3, 4, "String moved", "String copied")
again.reject([(again.d.hir, "editable", [])], "missing mut for reassignment")
again.wording("String isn’t Copy", "String is Copy", 2)
summary()
