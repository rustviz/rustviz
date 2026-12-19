"""Prove the borrow and the caller receipt, including both Ref operations."""
from observe_case import Trial, only, replace, summary
from rv3_borrows import issue_store
from rv3_link_o_caller import run


def check(path, owner, index, pair=False):
    reason = ("mutable reborrow of a fresh reference for caller" if pair
              else "direct reference into return slot")
    x = Trial(run, path, owner, index, expect=reason)
    b = x.b
    ids, hits, _ = x.claim
    assert len(ids) == 1 + pair and len(hits) == 1
    j, i = ids[0], ids[-1]
    q = b.events[j]
    l = q["place"]["local"]
    target = hits[0][0]
    m = x.d.marks[target]
    x.detach(0)
    for attr, val in (("role", "fn"), ("symbols", (m.symbols[0], "someone")),
                      ("symbols", ("missing", "caller")), ("end", m.end + 1),
                      ("words", [w + " " + w for w in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{attr: val}))], attr)
    h = m.endpoints[0]
    key = b.binding(m, h)
    for pos in (tuple(b.site(j)["span"]), (key.start, key.stop)):
        x.reject([(x.d.tokens, h, x.d.tokens[h] - {pos})], "disconnected token")
    x.reject([(x.d.hir, "definition", [])], "no declaration")
    x.reject([(x.d.hir, "use", [])], "no use")
    x.reject([(b.v[l], "ref", False)], "lender is not a reference")
    x.reject([(b.v[0], "ty", "&Other")], "different return type")
    x.reject([(b.v[0], "immutable_ref", not b.v[0]["immutable_ref"])], "return mutability")
    x.reject([(b.site(i), "macros", [[3, "print"]])], "different expansion")
    for n in ids:
        e = b.events[n]
        a = issue_store(b, n)
        x.change(n, "place", dict(e["place"], projection=[]))
        x.change(n, "kind", "Mut { kind: Default }" if e["kind"] == "Shared" else "Shared")
        x.change(n, "store", dict(local=l, projection=[]))
        if e["loan"] is None:
            raw = only(v for v in x.raw["events"] if v == e)
            regions = {**x.raw["inferred"], "99999": ""}
            x.reject([(raw, "region", 99999), (x.raw, "inferred", regions)], "wrong inferred region")
        else:
            x.change(n, "region", 99999)
        x.change(a, "auto_ref", False)
        x.change(a, "op", "Use")
        x.change(a, "type", "&Other")
        data = "inferred" if e["loan"] is None else "indexed"
        x.reject([(b.raw[data], str(e["region"]), "")], "no live reference")
        if e["loan"] is not None:
            x.reject([(b.raw["loans"][e["loan"]], "store", dict(local=l, projection=[]))], "other loan")
    x.wording("*" + x.d.columns[h], "other", 0)
    x.wording("immutable" if q["kind"] == "Shared" else "mutable", "different", 0)
    if pair:
        k = q["store"]["local"]
        x.reject([(b.v[k], "immutable_ref", True)], "intermediate is not mutable")
        x.wording("reborrow", "move", 0)
    else:
        x.wording("return value", "temporary", 0)
    return x


check("downgrade_through_call_1510", 6, 1)
check("known_bugs/1715_nested_downgrade", 3, 1)
check("stored_inputs_1888", 3, 10).wording("flag is true", "flag is false", 0)
check("borrow_wording_review_1909", 21, 14).wording("x₂", "x", 0)
check("join_after_early_exit", 8, 8).wording("n > 0", "n < 0", 0)
check("join_after_early_exit", 8, 20).wording("is false", "is true", 0)
check("call_reborrow_kinds", 4, 1, True)
check("call_reborrow_kinds", 4, 5, True)
check("edition2024/opaque_fork_end_1884", 7, 6, True)
summary()
