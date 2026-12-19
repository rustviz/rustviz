"""Check both declaration boundaries, item identity and the hidden receiver."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_closure_receipts import binding, closure_receipts, frame


def trial(name, owner, n):
    x = Trial(closure_receipts, name, owner, n)
    b = x.b
    e = b.events[n]
    k = e["place"]["local"]
    decl = binding(b, n)
    kind, via = frame(b, n, decl)
    assert x.claim[0] == (n,) and all(not b.reasons[j] for j in via)
    child = only(r for r in x.d.bodies.values() if r["kind"] == "Closure"
                 and r["source"]["span"][0] == decl[0])
    receiver = child["vars"][1]
    x.change(n, "op", "Use")
    x.change(n, "place", dict(local=0, projection=[]))
    x.change(n, "type", "()")
    x.reject([(receiver, "arg", False)], "hidden input")
    x.reject([(receiver, "ty", "()")], "receiver type")
    x.reject([(receiver["source"], "span", [0, 1])], "receiver expression")
    x.reject([(child["source"], "span", [0, 1])], "header")
    x.reject([(b.v[k]["pattern"], "span", [0, 1])], "pattern")
    for key in ("closure", "initializer", "definition"):
        x.reject([(x.d.hir, key, [])], key)
    if kind == "closure":
        shape = e["aggregate"]
        x.change(n, "aggregate", dict(shape, owner=owner))
        x.change(n, "aggregate", dict(shape, arity=shape["arity"]+1))
        for j in via:
            x.change(j, "ordinal", 9999)
            if b.events[j]["k"] == "Move":
                x.change(j, "move_out", [])
    else:
        resume = child["vars"][2]
        x.reject([(resume, "arg", False)], "resume argument")
        x.reject([(resume, "ty", "()")], "resume type")
    x.detach(0)
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    x.reject([(x.d.tokens, m.handle, set())], "missing binding token")
    for key, val in [("end", m.line+1), ("role", "line"), ("endpoints", (None, None))]:
        x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
    x.wording("a " + kind, "a tuple", 0)
    if decl[9] > decl[2]:
        line = only(label for label, physical in x.d.physical.items() if physical == decl[9])
        x.wording("ends on L" + str(line), "ends on L9999", 0)
        x.reject([(x.d.physical, line, 9999)], "display mapping")
        x.reject([(x.d.marks, target, replace(m, line=decl[9], end=decl[9]))], "misplaced opening")
    return x


trial("clos1_body_local", 3, 3)
trial("clos1_capture_events", 3, 64)
trial("closure_with_cond", 4, 6)
trial("combos/closure_captures_field_by_mut_for_destr_assign", 7, 8)
trial("combos/closure_with_let_wild_field_does_not_capture", 6, 8)
trial("shapes/cr_p17_try_closure", 3, 0)
trial("approx_async_135", 7, 5)
trial("vec_closure_cleanup_1779", 16, 0)
summary()
