"""An address or a pattern, with exact lending place and receiving binding."""
from observe_case import Trial, only, replace, summary
from rv3_link_o_projections import creation, measured, run, view
from rv3_transfers import payload


def trial(name, owner, n, kind, guarded=False):
    reason = "borrow of " + kind + " projection into " + ("guarded binding" if guarded else "binding")
    x = Trial(run, name, owner, n, expect=reason)
    b = x.b
    e = b.events[n]
    a, l, k, use, written = creation(b, n)
    p = e["place"]
    path = p["projection"]
    x.change(a, "op", "Use")
    x.change(a, "type", "&mut ()")
    x.change(a, "successor", [0, 0])
    x.change(n, "fields", ["other"])
    x.change(n, "store", dict(local=0, projection=[]))
    x.change(n, "kind", "Mut { kind: Default }" if e["kind"] == "Shared" else "Shared")
    x.change(n, "place", dict(local=l, projection=path[:-1]))
    x.reject([(b.v[k], "ref", False)], "not a reference")
    x.reject([(b.v[k], "guard_ref", True)], "guard view")
    x.reject([(b.v[k], "user", False)], "anonymous")
    if path[0] == "deref":
        x.reject([(b.v[l], "ref", False)], "no referent")
    if e["loan"] is None:
        regions = "inferred"
        x.reject([(b.v[l], "immutable_ref", False)], "not shared")
    else:
        regions = "indexed"
        x.change(n, "loan", 999999)
        x.reject([(x.raw["loans"][e["loan"]], "place", dict(local=l, projection=[]))], "other loan")
    x.reject([(x.raw[regions], str(e["region"]), "")], regions)
    for j in (0, 1):
        x.detach(j)
        x.wording("mutable", "shared", j)
        m = x.claim[1][j][0]
        mark = x.d.marks[m]
        for edit in (dict(role="line"), dict(end=mark.end+1), dict(words=[s+" "+s for s in mark.words])):
            x.reject([(x.d.marks, m, replace(mark, **edit))], next(iter(edit)))
        if not j:
            source, dest = (b.binding(mark, h) for h in mark.endpoints)
            for attr in ("endpoints", "symbols"):
                x.reject([(x.d.marks, m, replace(mark, **{attr: getattr(mark, attr)[::-1]}))], attr)
    hir = x.d.hir
    for key in (source, dest):
        for item in ("definition", "binding"):
            x.reject([(hir, item, [h for h in hir[item] if h[:2] != (key.start, key.stop)])], item)
    x.reject([(hir, "use", [u for u in hir["use"] if u[5:7] != (source.start, source.stop)])], "source use")
    if guarded:
        loan, store, alias = view(b, a, dest)
        x.change(loan, "place", dict(local=l, projection=[]))
        x.change(store, "op", "Use")
        x.reject([(b.v[b.events[alias]["place"]["local"]], "guard_ref", False)], "no guard view")
        x.reject([(hir, "guard", [])], "not guarded")
    if written:
        for item in ("field", "initializer", "address"):
            x.reject([(hir, item, [])], item)
    if kind == "field":
        ids = tuple(s["field"] for s in path)
        x.reject([(x.d.members[source], ids, "other")], "membership")
        if e["kind"] != "Shared":
            x.reject([(hir, "editable", [])], "mutability")
    elif kind == "variant":
        case, _, v, _, _ = payload(b, n)
        x.change(case[4], "input", dict(local=0, projection=[]))
        x.reject([(v, "name", "Other")], "variant tag")
        if path[0] != "deref":
            x.reject([(hir, "case", [])], "missing cases")
            x.reject([(hir, "payload", [])], "missing payload")
    else:
        slot = path[-1]["constant_index"]
        x.reject([(slot, "offset", 99999)], "offset")
        x.reject([(slot, "min_length", 99999)], "minimum")
        x.reject([(b.v[l], "ty", "&[()]")], "element type")
        if kind == "slice":
            via = measured(b, n, slot["min_length"])
            _, cmp, _, limit, *_ = via
            x.change(cmp, "operator", "Lt")
            x.change(limit, "usize", 99999)
            meta = only(j for j in via if b.events[j].get("operator") == "PtrMetadata")
            x.change(meta, "operator", "Len")
            if b.v[l]["immutable_ref"]:
                x.change(via[-1], "place", dict(local=0, projection=[]))
            else:
                x.change(via[-1], "input", dict(local=0, projection=[]))
    return x


x = trial("borrow_stored_through_local_ref", 11, 15, "field")
x.wording("o.inner", "o.n", 0)
x.wording("requires mut on o", "requires mut on ri", 0)
x = trial("or_pattern_nested_ref", 3, 19, "field")
x.wording("t.1.0", "t.1.1", 0)
x = trial("arm_ref_binding_value_1327", 4, 15, "variant")
for j in (0, 1):
    x.wording("Some arm", "None arm", j)
trial("match_guard_temporary_1167", 5, 5, "variant", True)
x = trial("arm_ref_binding_passed_on_1327", 4, 15, "variant")
x.wording("*o2", "o2", 0)
x = trial("combos/enum_try_op_after_partial_move", 10, 6, "variant")
x.wording("second field", "first field", 0)
x = trial("combos/disjoint_slice_split_at_mut_vs_indexing", 3, 3, "array")
x.wording("[0]", "[1]", 0)
x = trial("combos/slice_pat_at_rest_mut_split", 3, 18, "slice")
x.wording("2+ elements", "3+ elements", 0)
x = trial("crfix2_slice_from_end", 3, 20, "slice")
x.wording("last element", "first element", 0)
summary()
