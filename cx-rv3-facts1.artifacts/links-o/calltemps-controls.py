"""An extended loan has an exact maker, receiver and distinct end."""
from observe_case import Trial, replace, summary
from rv3_calls import call
from rv3_link_o_calltemps import fresh, run
from rv3_observe import only


def trial(name, owner, i, end=None):
    n = i if end is None else end
    reason = "explicit borrow of a fresh call result" if i == n else "call-result loan ends on return"
    a = Trial(run, name, owner, n, expect=reason)
    b = a.b
    assert list(a.claim[0]) == [n]
    c, part, store, decl = fresh(b, i)
    j = c.result
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    a.change(i, "loan", 999999)
    a.change(i, "region", 999999)
    a.change(i, "kind", "Shared" if q["kind"] != "Shared" else "Mut { kind: Default }")
    a.change(i, "store", dict(local=0, projection=[]))
    a.change(i, "place", dict(local=k, projection=[]))
    a.change(store, "op", "Use")
    a.change(store, "type", "&mut Other")
    a.reject([(b.raw["indexed"], str(q["region"]), "")], "region membership")
    a.reject([(b.raw["loans"][q["loan"]], "at", [0, 0])], "other loan")
    a.reject([(b.v[k], "ref", False)], "other holder")
    a.reject([(b.v[l], "needs_drop", not b.v[l]["needs_drop"])], "drop type")
    a.reject([(b.v[l], "user", True)], "named producer")
    a.change(j, "successor", [0, 0])
    a.change(j, "op", "Use")
    a.change(j, "type", "Other")
    a.change(j, "callee", "other")
    a.reject([(c.block, "call_source", "OverloadedOperator")], "other call")
    hir = b.d.hir
    for key, span in [("initializer", decl[:2]), ("address", decl[:2]), ("application", c.written[:2]),
                      ("definition", tuple(b.v[k]["source"]["span"]))]:
        a.reject([(hir, key, [v for v in hir[key] if v[:2] != span])], "missing " + key)
    if part:
        a.change(i, "fields", ["other"])
        a.reject([(hir, "field", [v for v in hir["field"] if v[6:8] != c.written[:2]])], "field operand")
        x = dict(local=l, projection=[{"field": 19}])
        a.reject([(q, "place", x), (a.raw["loans"][q["loan"]], "place", x)], "field index")
    marks = a.d.marks
    for pos, (z, *_) in enumerate(a.claim[1]):
        a.detach(pos)
        m = marks[z]
        a.reject([(marks, z, replace(m, role="line"))], "mark role")
        a.reject([(marks, z, replace(m, words=[s + " " + s for s in m.words]))], "repeated")
        if m.role == "arrow":
            glyph = only(t.m for t in b.lines[m.line] if t.m.role == "fn" and t.m.endpoints == m.endpoints)
            a.reject([(b.d.tokens, glyph.handle, [])], "no token on function glyph")
            a.reject([(marks, z, replace(m, symbols=m.symbols[::-1]))], "maker symbol")
    start = int(end is not None)
    a.wording(c.target() + "’s result", "wrong’s result", start)
    a.wording("mutable", "shared", start + 1)
    if end is not None:
        e = b.events[n]
        if len(b.raw["loans"]) > 1:
            a.change(n, "loan", (e["loan"] + 1) % len(b.raw["loans"]))
        a.change(n, "place", q["store"])
        a.change(n, "successor", [0, 0])
        a.change(n, "imaginary", True)
        a.reject([(b.raw, "region_exits", [x for x in b.raw["region_exits"]
                                           if x != [e["successor"], e["loan"]]])], "missing exit")
        a.change(call(b, n).result, "callee", "different")
        a.wording("created for ", "created for another ", 0)
        a.wording(" ends", " continues", 0)
    return a


trial("cn1_census_producers", 9, 1)
trial("borrow_call_result_no_drop_1155", 12, 6)
trial("ref_to_call_temp_1209", 5, 6)
trial("extended_temp_projection_1165", 11, 112).wording("field age", "field name", 0)
trial("rv3_facts_review_1833", 55, 5, 12).wording("first field", "second field", 0)
trial("borrow_call_result_no_drop_1155", 12, 26, 326).wording("println!", "format!", 0)
trial("borrow_call_result_no_drop_1155", 12, 377, 384).wording("next", "iter", 0)
a = trial("let_temp_dropped_at_panic", 3, 2, 20)
for other in ("In the then arm, ", "On this path, ", ""):
    a.wording("In the else branch, ", other, 0)
summary()
