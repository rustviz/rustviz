"""Each field, its resolved root and the adjustment after the address."""
from observe_case import Trial, replace, summary
from rv3_link_o_reffields import access, run, supplied


def check(path, owner, n, field, reason="borrow of a field through a reference"):
    x = Trial(run, path, owner, n, expect=reason)
    b = x.b
    e = b.events[n]
    l, k = e["place"]["local"], e["store"]["local"]
    a, key, use = access(b, n)
    x.change(n, "fields", e["fields"][:-1] + ["not_this_member"])
    x.change(n, "place", dict(local=l, projection=e["place"]["projection"][1:]))
    x.change(n, "store", dict(local=0, projection=[]))
    x.change(n, "kind", "Mut { kind: Default }" if e["kind"] == "Shared" else "Shared")
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    x.change(a, "successor", [0, 0])
    x.reject([(b.v[l], "ref", False)], "root type")
    x.reject([(b.v[l], "guard_ref", True)], "guard root")
    x.reject([(b.v[k], "copy_type", not b.v[k]["copy_type"])], "recipient type")
    if e["loan"] is not None:
        x.change(n, "loan", 999999)
        x.reject([(x.raw["indexed"], str(e["region"]), "")], "no indexed region")
        for j in range(1, len(e["place"]["projection"])):
            path = list(e["place"]["projection"])
            path[j] = {"field": path[j]["field"] + 1}
            x.change(n, "place", dict(e["place"], projection=path))
        x.reject([(x.raw["loans"][e["loan"]], "place", dict(local=l, projection=[]))], "loan projection")
    else:
        x.reject([(x.raw["inferred"], str(e["region"]), "")], "no region")
        x.reject([(b.v[l], "immutable_ref", False)], "wrong root mutability")
        if e["fields"][-1].isdecimal():
            x.change(n, "place", dict(e["place"], projection=["deref", {"field": 1}]))
    hir = x.d.hir
    for obj in ("definition", "binding"):
        x.reject([(hir, obj, [h for h in hir[obj] if h[:2] != (key.start, key.stop)])], obj)
    for obj in ("address", "use", "field"):
        x.reject([(hir, obj, [])], obj)
    x.reject([(hir, "use", [(*h[:5], 0, 1, *h[7:]) if h == use else h for h in hir["use"]])],
             "different definition")
    y = b.site(n)["span"][1]
    for j, expr in enumerate(hir["field"]):
        if expr[4] == b.owner and expr[0] == use[0] and expr[1] <= y:
            x.reject([(hir["field"], j, (*expr[:-1], "not_this_member"))], "field spelling")
            x.reject([(hir["field"], j, (*expr[:6], 0, 1, *expr[8:]))], "field base")
    x.wording(field, "elsewhere", 0)
    for j, (target, *_) in enumerate(x.claim[1]):
        x.wording("mutable", "unknown", j)
        x.detach(j)
        m = b.by_target[target].m
        for attr, value in (("role", "title"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                            ("words", [s + " " + s for s in m.words])):
            x.reject([(x.d.marks, target, replace(m, **{attr: value}))], attr)
        if not j:
            x.reject([(x.d.marks, target, replace(m, symbols=("wrong", m.symbols[1])))], "field symbol")
    if reason == named:
        x.reject([(hir, "initializer", [])], "different initializer")
        x.reject([(b.v[k], "user", False)], "unnamed")
    if reason == call:
        c, slot, (_, _, j, stage, u) = supplied(b, n, a)
        x.change(j, "place", dict(local=l, projection=["deref"]))
        x.change(j, "kind", "Mut { kind: Default }")
        x.change(stage, "auto_ref", not b.events[stage]["auto_ref"])
        x.change(u, "ordinal", 0)
        x.change(u, "copy_type", False)
        x.change(u, "move_out", [])
        x.reject([(c.block["arguments"][slot - 1], "span", [0, 1])], "argument")
        if not b.events[a]["auto_ref"]:
            x.change(c.result, "callee", "std::ops::DerefMut::deref_mut")
            x.change(c.result, "type", "&Other")
    return x


named = "borrow of a dereferenced field projection into binding"
call = "field address and reborrow for a call"
check("field_read_through_ref", 19, 1, "self.label")
check("field_mut_borrow_through_ref", 11, 65, "r.inner.v")
check("p4_direct_holders", 23, 25, "pair.0")
check("p4_reference_segments", 16, 8, "r.left").wording("flag is true", "flag is false")
check("return_reborrow_tail_784", 12, 12, "self.s").wording("0 arm", "8 arm")
check("field_read_through_ref", 22, 3, "p.name", named)
check("p4_reference_segments", 13, 14, "r.left", named)
check("field_read_through_ref", 22, 64, "p.name", call).wording("in look", "in other", 0)
check("two_field_borrow_through_ref_1080", 14, 9, "self.other", call).wording("b in pick", "a in pick", 0)
check("known_bugs/1823_shared_ref_of_mut_siblings", 18, 155, "r8.x", call).wording("push", "len", 0)
check("combos/reborrow_two_phase_disjoint_vec_push", 7, 5, "p.b", call).wording("conversion", "result", 0)
summary()
