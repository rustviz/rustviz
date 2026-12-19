"""Distinguish the return store from either creation of a reference."""
from observe_case import Trial, replace, summary
from rv3_borrows import issued
from rv3_link_caller_stores import caller_stores


def check(f, o, n, pair=False):
    t = Trial(caller_stores, f, o, n)
    b, d = t.b, t.d
    stores, ((target, *_),), _ = t.claim
    assert len(stores) == 1 + pair
    assert b.events[stores[-1]]["place"] == dict(local=0, projection=[])
    m = d.marks[target]
    h = m.endpoints[0]
    symbol = d.columns[h]
    t.detach(0)
    for key, val in (("role", "dot"), ("symbols", (m.symbols[0], "other")),
                     ("endpoints", (h, h)), ("end", m.end + 1)):
        t.reject([(d.marks, target, replace(m, **{key: val}))], key)
    for seq in ("definition", "use"):
        t.reject([(d.hir, seq, [])], "wrong " + seq)
    t.reject([(d.tokens, h, set())], "detached source")
    t.wording("*" + symbol, "*other", 0)
    t.wording("reborrow" if pair else "return value", "copy" if pair else "another local", 0)
    for a in stores:
        i = issued(b, a)
        assert i is not None and not b.reasons[i]
        q, w = b.events[i], b.events[a]
        v = b.v[w["place"]["local"]]
        for attr, val in (("op", "Use"), ("type", "&Other"), ("place", q["place"]),
                          ("input", q["place"]), ("auto_ref", False), ("unsize_slice", True),
                          ("fields", ["0"]), ("constant", True), ("successor", [0, 3]),
                          ("repr", dict(w["repr"], glue=True))):
            t.change(a, attr, val)
        for attr in ("ref", "immutable_ref", "copy_type", "needs_drop", "guard_ref", "user", "arg"):
            t.reject([(v, attr, not v[attr])], "destination " + attr)
        t.change(i, "store", q["place"])
        t.change(i, "place", dict(q["place"], projection=[]))
        t.change(i, "kind", "Shared" if q["kind"] != "Shared" else "Mut { kind: Default }")
        t.change(i, "fields", ["1"])
        regions = b.raw["inferred" if q["loan"] is None else "indexed"]
        t.reject([(regions, str(q["region"]), "")], "reference unavailable")
        if q["loan"] is not None:
            t.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "different loan")
        t.reject([(b.site(i), "macros", [[17, "assert"]])], "expansion")
        t.reject([(b.blocks[q["at"][0]], "cleanup", True)], "unwind")
    t.wording("immutable" if q["kind"] == "Shared" else "mutable", "another", 0)
    return t


check("downgrade_through_call_1510", 6, 2)
check("known_bugs/1715_nested_downgrade", 3, 2)
check("stored_inputs_1888", 3, 11).wording("flag is true", "flag is false", 0)
check("borrow_wording_review_1909", 21, 15).wording("x₂", "x", 0)
check("join_after_early_exit", 8, 9).wording("n > 0", "n < 0", 0)
check("join_after_early_exit", 8, 21).wording("is false", "is true", 0)
check("call_reborrow_kinds", 4, 2, True)
check("call_reborrow_kinds", 4, 6, True)
check("edition2024/opaque_fork_end_1884", 7, 7, True)
summary()
