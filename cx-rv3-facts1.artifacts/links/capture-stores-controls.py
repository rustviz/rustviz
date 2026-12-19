"""A closure's inner Ref store needs its own scoped start on the actual capture."""
from observe_case import Trial, only, replace, summary
from rv3_link_capture_stores import capture_stores, environment
from rv3_link_o_captureloans import field_use, invoke


def check(file, owner, n):
    t = Trial(capture_stores, file, owner, n)
    b = t.b
    d = b.d
    assert t.claim[0] == (n,) and len(t.claim[1]) == 1
    i = only(b.peers(b.events[n]["at"], "Borrow"))
    q = b.events[i]
    f = only(f for f in environment(b) if f.place == q["place"])
    key = f.binding
    use, callable_value = field_use(b, f, i)
    t.detach(0)
    target = t.claim[1][0][0]
    m = d.marks[target]
    t.wording("Inside the closure", "Before the closure", 0)
    t.wording("the captured " + key.name, "the captured other", 0)
    t.wording("immutable" if q["kind"] == "Shared" else "mutable", "unspecified", 0)
    for attr, val in [("role", "arrow"), ("endpoints", ("other", None)), ("end", 9999)]:
        t.reject([(d.marks, target, replace(m, **{attr: val}))], attr)
    if m.lane:
        t.reject([(d.marks, target, replace(m, lane=""))], "removed creation lane")
    for token in (use, (key.start, key.stop)):
        t.reject([(d.tokens, m.handle, d.tokens[m.handle] - {token})], "code link")
    for k in ("closure", "use", "application" if callable_value else "address"):
        t.reject([(d.hir, k, [])], "missing " + k)
        t.reject([(d.hir, k, d.hir[k] * 2)], "duplicate " + k)
    debug = only(z for z in b.v[1]["names"] if z["place"] == f.place)
    t.reject([(debug, "name", "other")], "debug name")
    t.reject([(debug["place"], "projection", [dict(field=91)])], "debug projection")
    t.reject([(b.v[1], "ty", "&Other")], "closure receiver")
    a = f.parent
    ctor = only(e for e in a.raw["events"] if e == a.events[f.creation])["aggregate"]
    arg = only(e for e in a.raw["events"] if e == a.events[f.operand])
    t.reject([(ctor, "owner", 9999)], "other closure")
    t.reject([(ctor, "arity", ctor["arity"] + 1)], "arity")
    t.reject([(arg, "ordinal", 999)], "capture slot")
    t.reject([(arg, "type", "Other")], "capture type")
    t.change(i, "place", dict(local=1, projection=[dict(field=99)]))
    t.change(i, "store", dict(local=0, projection=[]))
    t.change(i, "fields", ["other"])
    t.change(i, "kind", "other")
    t.change(n, "op", "Use")
    t.change(n, "type", "&Other")
    t.change(n, "successor", [0, 0])
    t.reject([(b.v[q["store"]["local"]], "user", True)], "named slot")
    if q["loan"] is not None:
        t.reject([(b.raw["loans"][q["loan"]], "store", dict(local=0, projection=[]))], "loan store")
    else:
        t.reject([(b.raw["inferred"], str(q["region"]), "")], "inferred region")
    if callable_value:
        c, via = invoke(b, i, n)
        t.change(via[0], "ordinal", 4)
        t.change(n, "auto_ref", False)
        t.change(c.result, "callable", "other")


check("alias_d_capture", 9, 2)
check("approx_closure_body_133", 5, 4)
check("approx_closure_body_133", 6, 4)
check("closure_value_not_resource", 11, 3)
check("combos/closure_in_loop_uses_mem_replace_to_stay_fnmut", 5, 4)
check("match_with_closure_arms", 5, 4)
check("match_with_closure_arms", 6, 4)
check("known_bugs/1689_kept_field_loans", 46, 2)
check("known_bugs/1689_kept_field_loans", 47, 2)
check("rv3_closure_review", 22, 2)
check("unwind_paths_1884", 10, 8)
summary()
