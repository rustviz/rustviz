"""Pin the two ends of the loan at the result's own temporary column."""
from observe_case import Trial, replace, summary
from rv3_link_o_extended import run, source
from rv3_observe import only


def trial(name, owner, i, n=None, joined=False):
    why = ("explicit borrow on a temporary result column" if n is None else
           "possible end of temporary result loan" if joined else "temporary result loan ends on return")
    x = Trial(run, name, owner, i if n is None else n, expect=why)
    b = x.b
    c, a, _ = source(b, i)
    f = c.result
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    assert x.claim[0] == (x.index,)
    x.change(i, "loan", 999999)
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(i, "region", 999999)
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(a, "op", "Use")
    x.change(a, "type", "&mut ()")
    x.reject([(b.raw["loans"][q["loan"]], "at", [0, 0])], "wrong loan")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "no region")
    x.reject([(b.v[k], "ref", False)], "no ref")
    x.reject([(b.v[l], "needs_drop", False)], "glue")
    x.reject([(b.v[l], "user", True)], "user slot")
    x.change(f, "type", "bool")
    x.change(f, "op", "Use")
    x.change(f, "successor", [0, 0])
    x.change(f, "callee", "wrong")
    x.reject([(c.block, "call_source", "OverloadedOperator")], "call mode")
    hir = b.d.hir
    for key, span in [("address", tuple(b.site(i)["span"])), ("application", c.written[:2])]:
        x.reject([(hir, key, [h for h in hir[key] if h[:2] != span])], "missing " + key)
    if b.root(k):
        pat = b.v[k]["pattern"]
        x.reject([(hir, "definition", [h for h in hir["definition"] if list(h[:2]) != pat["span"]])], "name")
        x.reject([(hir, "initializer", [h for h in hir["initializer"] if list(h[10:12]) != pat["span"]])], "let")
        x.reject([(b.v[k], "guard_ref", True)], "guard slot")
    if q["fields"]:
        x.change(i, "fields", ["other"])
        x.reject([(hir, "field", [h for h in hir["field"] if h[6:8] != c.written[:2]])], "other field")
        p = dict(local=l, projection=[{"field": 99}])
        x.reject([(q, "place", p), (x.raw["loans"][q["loan"]], "place", p)], "other index")
    marks = x.d.marks
    for h, (z, *_) in enumerate(x.claim[1]):
        x.detach(h)
        m = marks[z]
        for key, val in (("end", m.end+1), ("role", "line"), ("words", [s + " " + s for s in m.words])):
            x.reject([(marks, z, replace(m, **{key: val}))], key)
        if m.lane:
            x.reject([(marks, z, replace(m, lane=""))], "no lane")
        if m.role == "arrow":
            glyph = only(t.m for t in b.lines[m.line] if t.m.role == "fn" and t.m.endpoints == m.endpoints)
            x.reject([(b.d.tokens, glyph.handle, [])], "no glyph")
            x.reject([(marks, z, replace(m, symbols=m.symbols[::-1]))], "maker symbol")
    x.wording(c.target() + "’s result", "another’s result", int(n is not None))
    x.wording("immutable", "mutable", int(n is not None))
    if n is not None:
        e = b.events[n]
        x.change(n, "place", q["store"])
        x.change(n, "successor", [0, 0])
        x.change(n, "imaginary", True)
        x.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                           if v != [e["successor"], e["loan"]]])], "missing exit")
        if joined:
            x.wording("possible ", "", 0)
        else:
            x.wording("println!", "dbg!", 0)
    return x


name = "branch_extended_temp_1397"
trial(name, 9, 6).wording("When c is true", "When c is false", 0)
staged = trial(name, 10, 8)
staged.wording("L42", "L43", 2)
staged.wording("n == 0", "n == 1", 0)
trial(name, 10, 8, 73, True).wording("created for r", "created for q", 0)
trial(name, 13, 5, 47, True).wording("When c is true", "When c is false", 1)
trial(name, 16, 10).wording("d is true", "d is false", 0)
trial("guard_arm_pairing_row_1441", 4, 31).wording("n > 0", "n < 0", 0)
trial("combos/temp_ext_inside_struct_literal_ref_field", 6, 1)
trial("ext_temp_in_some_or_array_1357", 4, 14).wording("field name", "field age", 0)
trial("ext_temp_in_some_or_array_1357", 4, 14, 143).wording("field name", "field age", 0)
trial("ext_temp_in_some_or_array_1357", 4, 7, 142)
summary()
