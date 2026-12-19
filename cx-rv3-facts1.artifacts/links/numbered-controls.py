"""Numbered arguments, closure frames and unused caller references."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_captures import closure_at
from rv3_link_numbered import numbered


def trial(name, owner, n):
    x = Trial(numbered, name, owner, n)
    b = x.b
    q = b.events[n]
    i = only(b.peers([0, 0], "Parameter", q["place"]))
    v = b.v[q["place"]["local"]]
    x.reject([(x.d.hir, "parameter", [])], "absent parameter")
    x.reject([(v, "arg", False)], "not an argument")
    x.reject([(v["source"], "span", [1, 2])], "pattern span")
    x.reject([(v, "ref", not v["ref"])], "reference")
    x.change(i, "place", dict(local=0, projection=[]))
    if v["ref"]:
        x.reject([(v, "immutable_ref", not v["immutable_ref"])], "reference mode")
        x.reject([(v, "copy_type", not v["copy_type"])], "copyability")
    if q["k"] == "CallerBoundary":
        x.change(n, "unused_entry", False)
        x.change(n, "place", dict(local=0, projection=[]))
        x.reject([(b.blocks[q["at"][0]], "targets", [[0, 0]])], "not terminal")
    seen = set()
    for j, (target, *spans) in enumerate(x.claim[1]):
        mark = x.d.marks[target]
        if target not in seen:
            seen.add(target)
            x.detach(j)
            for k, val in [("symbols", ("x", "y")), ("role", "line"), ("end", mark.end + 1)]:
                x.reject([(x.d.marks, target, replace(mark, **{k: val}))], k)
            if mark.role != "closure_frame":
                h = mark.handle or mark.endpoints[1]
                x.reject([(x.d.axes, h, x.d.axes[h] + 20)], "moved axis")
                x.reject([(x.d.columns, h, "(parameter 0)")], "another header")
            else:
                x.reject([(x.d.hir, "closure", [])], "missing closure")
                parent = x.d.bodies[b.owner]
                creation = only(e for e in parent["events"] if closure_at(e) == b.body)
                x.reject([(creation["aggregate"], "owner", -1)], "different child")
                x.reject([(b.v[1], "ty", "()")], "closure receiver")
        for style, (start, size) in enumerate(spans):
            for j in range(start, start + size):
                cue, body = b.by_target[target].words[style][j]
                words = list(mark.words)
                words[style] = words[style].replace(cue + body, "No evidence.")
                x.reject([(x.d.marks, target, replace(mark, words=words))], "clause " + str(style))
    return x


a = trial("aggregate_hold_end_1941", 3, 0)
a.wording("immutable reference", "mutable reference")
a.wording("binds no name", "binds this name")
t = a.claim[1][0][0]
m = a.d.marks[t]
same = a.d.marks[735]
assert m.column == same.column and m.handle != same.handle
a.reject([(a.d.marks, t, replace(m, handle=same.handle, endpoints=same.endpoints, symbols=same.symbols))],
         "same number in another body")
trial("aggregate_hold_end_1941", 3, 2)
trial("aggregate_hold_end_1941", 23, 6)
r = trial("alias_d_other", 3, 13)
r.wording("mutable reference", "immutable reference", 0)
r.wording("parameter 1", "parameter 2", 1)
trial("folded_join_1966", 3, 0)
trial("param_ref_binding_own", 8, 1)
trial("param_ref_value_column", 3, 1)
u = "unbound_param_drop_1243"
trial(u, 7, 5)
trial(u, 7, 2)
# The same pair of words is reachable from a dot and an arrow.
for index in (0, 1):
    g = Trial(numbered, u, 6, index)
    g.equivalent(0, "a value", "an immutable reference")
c = trial("approx_closure_body_133", 7, 1)
c.wording("passed to map", "passed to filter")
c.reject([(c.d.hir, "argument", [])], "closure call input")
z = trial("rv3_issues/1691_move_and_named_closure", 4, 3)
z.wording("never uses", "uses")
z.wording("argument 1", "argument 2")
g = trial("issue_1909_review_closure", 8, 1)
g.wording("line 20", "line 21")
g.reject([(g.d.hir, "initializer", [])], "missing let initializer")
trial("rv3_1954_inline_calls", 11, 1)
trial("rv3_closure_review", 12, 1)
summary()
