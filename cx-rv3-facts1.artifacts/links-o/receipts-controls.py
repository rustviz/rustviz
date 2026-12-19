"""An arrow and its recipient witness one explicit Ref, never another store."""
from observe_case import Trial, replace, summary
from rv3_link_o_receipts import creation, run


def trial(name, owner, n):
    a = Trial(run, name, owner, n, expect="explicit borrow on arrow and recipient")
    assert list(a.claim[0]) == [n]
    j, l, k, decl, use = creation(a.b, n)
    q = a.b.events[n]
    a.change(n, "store", {"local": 0, "projection": []})
    a.change(n, "place", {"local": l, "projection": [] if q["place"]["projection"] else ["deref"]})
    a.change(n, "kind", "Shared" if q["kind"] != "Shared" else "Mut { kind: Default }")
    a.change(j, "op", "Use")
    a.change(j, "type", "&mut ()")
    a.change(j, "successor", [0, 0])
    a.reject([(a.raw["vars"][k], "ref", False)], "destination is not a ref")
    a.reject([(a.raw["vars"][l], "ty", "u128")], "wrong referent")
    a.reject([(a.raw["vars"][k], "guard_ref", True)], "guard view")
    if q["loan"] is None:
        regions = "inferred"
        a.reject([(a.raw["vars"][l], "immutable_ref", False)], "unindexed source")
    else:
        regions = "indexed"
        a.change(n, "region", 999999)
        a.change(n, "loan", 999999)
        ix = q["loan"]
        a.reject([(a.raw["loans"], ix, dict(a.raw["loans"][ix], activate=q["at"]))], "two phase")
        a.reject([(a.raw["loans"][ix], "at", [99999, 0])], "wrong loan")
    a.reject([(a.raw[regions], str(q["region"]), "")], regions)
    hir = a.d.hir
    for key, match in (("initializer", decl), ("use", use)):
        a.reject([(hir, key, [r for r in hir[key] if r != match])], "missing " + key)
    a.reject([(hir, "address", [r for r in hir["address"] if r[:2] != decl[:2]])], "no address")
    other = (*use[:5], *decl[10:12], *use[7:])
    a.reject([(hir["use"], hir["use"].index(use), other)], "different definition")
    a.reject([(hir, "use", [*hir["use"], other])], "ambiguous use")
    a.reject([(hir, "definition", [h for h in hir["definition"] if not
                                   decl[10] <= h[0] < h[1] <= decl[11]])], "destination definition")
    if not q["place"]["projection"] and q["kind"] != "Shared":
        a.reject([(hir, "editable", [r for r in hir["editable"] if r[:2] != use[5:7]])], "mutability")
    for i in (0, 1):
        a.detach(i)
        pos = a.claim[1][i][0]
        m = a.d.marks[pos]
        for change in (dict(role="line"), dict(end=m.end + 1)):
            a.reject([(a.d.marks, pos, replace(m, **change))], next(iter(change)))
        if i == 0:
            for attr in ("symbols", "endpoints"):
                a.reject([(a.d.marks, pos, replace(m, **{attr: getattr(m, attr)[::-1]}))], "reverse " + attr)
        a.reject([(a.d.marks, pos, replace(m, words=[s + " " + s for s in m.words]))], "duplicate")
    a.wording("mutable", "shared", 0)
    a.wording("mutable", "shared", 1)
    return a


a = trial("advanced_deref", 3, 4)
a.wording("requires mut on y", "requires mut on z", 0)
a.wording("y", "x", 0)
a.wording("z", "y", 1)
a = trial("coerced_reborrow_arrow_926", 6, 5)
a.wording("*ge", "ge", 0)
a = trial("alias_d_other", 5, 10)
a.wording("second", "first", 0)
a = trial("intj_d36_reference_copy", 3, 25)
a.wording("*y", "*w", 0)
a = trial("assign_branch_mut_ref_arms_1393", 3, 24)
for j in (0, 1):
    a.wording("When s.len() > 0, ", "On this path, ", j)
    a.wording("When s.len() > 0, ", "", j)
    a.wording("When s.len() > 0, ", "When s.len() < 0, ", j)
summary()
