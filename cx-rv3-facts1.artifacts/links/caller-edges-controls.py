"""The caller and current slot must end direct use on exactly the same edge."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_boundaries import edges
from rv3_link_caller_edges import caller_edges
from rv3_observe import READS


def trial(name, owner, n):
    x = Trial(caller_edges, name, owner, n)
    b = x.b
    i, j = x.claim[0]
    assert (b.events[i]["k"], b.events[j]["k"]) == ("ReferenceBranch", "CallerBoundary")
    e = b.events[i]
    block = b.blocks[e["at"][0]]
    to = e["successor"]
    other = list(only(point for point in set(edges(b, e["at"])) if point != tuple(to)))
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    l = e["place"]["local"]
    x.detach(0)
    for key, val in [("endpoints", (None, None)), ("role", "line"), ("end", m.line + 1)]:
        x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
    x.wording("no further direct use", "another direct use")
    x.wording("direct use of", "direct use by")
    x.reject([(x.d.hir, "parameter", [])], "missing HIR parameter")
    x.reject([(b.v[l], "ref", False)], "non-reference argument")
    x.reject([(b.v[l], "arg", False)], "non-argument slot")
    x.reject([(block, "tested", None)], "missing tested place")
    x.reject([(block, "targets", [other])], "removed edge")
    x.reject([(block, "switch", [])], "no switch")
    p = dict(local=0, projection=[])
    param = only(b.peers([0, 0], "Parameter", e["place"]))
    x.change(param, "place", p)
    for q in (i, j):
        x.change(q, "successor", other)
        x.change(q, "place", p)
        x.change(q, "imaginary", True)
    read = only(b.peers(e["at"], READS))
    x.change(read, "ordinal", 1)
    x.change(read, "copy_type", False)
    x.change(read, "place", p)
    x.change(read, "type", "()")
    x.change(read, "op", "Use")
    if b.events[read]["k"] == "Move":
        x.change(read, "move_out", [])
        store = b.definition(read)
        x.change(store, "type", "()")
        x.change(store, "op", "Cast")
    else:
        x.change(read, "move_out", [1])
    return x


def lane(x, other):
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    x.reject([(x.d.marks, target, replace(m, lane=other))], "sibling lane")


p = "p4_reference_segments"
a = trial(p, 34, 8)
a.wording("When flag is true", "When flag is false")
a.wording("right", "left")
a.change(6, "type", "u8")
a.reject([(a.d.hir, "use", [])], "predicate binding")
lane(a, "15.1")
z = trial(p, 34, 11)
z.wording("else branch", "then branch")
lane(z, "15.0")
z.reject([(z.d.hir, "leg", [])], "missing else")
nested = "rv3_issues/1693_returned_first_mut"
c = trial(nested, 3, 17)
lane(c, "10.1/14.0")
lane(c, "10.0/14.1")
c.wording("and d is true", "and d is false")
trial(nested, 3, 18)
m = trial("arm_ref_binding_passed_on_1327", 4, 6)
m.wording("None arm", "Some arm")
m.change(2, "input", dict(local=1, projection=[]))
m.change(2, "variants", list(reversed(m.b.events[2]["variants"])))
j = trial("edition2024/rv3_1969_00272", 7, 348)
j.change(343, "callee", "other")
j.change(343, "successor", [0, 0])
y = trial("edition2024/progen_1906_1127_17_oracle_moved", 8, 102)
y.wording("o.is_some() is false", "o.is_some() is true")
y.change(97, "arity", 0)
y.reject([(y.d.hir, "application", [])], "missing method")
q = trial("borrow_wording_review_1909", 43, 19)
q.wording("n > 5", "n > 2")
q.change(16, "operator", "Lt")
q.reject([(q.d.hir, "operation", [])], "missing comparison")
trial("borrow_wording_review_1909", 43, 22)
f = trial("shapes/v13_s39_big150", 13, 72)
f.change(58, "callee", "std::cmp::PartialEq::ne")
f.wording("item.name == name", "item.name != name")
r = trial("rv3_call_relationships", 21, 4)
r.change(2, "bool", True)
r.reject([(r.d.hir, "literal", [])], "missing literal")
r.wording("constant tests true", "constant tests false")
trial("rv3_call_relationships", 21, 7)
d = "one_line_diamond_1306_1308_1309"
u = trial(d, 8, 4)
u.reject([(u.d.hir, "leg", [])], "missing integer patterns")
u.wording("other than 0", "other than 1")
w = trial(d, 14, 19)
w.wording("When c is true and d is false", "When c is false and d is false")
assert all(not w.b.reasons[n] for n in (10, 11, 12, 13))
summary()
