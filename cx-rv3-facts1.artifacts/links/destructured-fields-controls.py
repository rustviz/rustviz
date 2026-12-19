"""A named product, the hidden binding and scratch place, then the exact user write."""
from observe_case import Trial, replace, summary
from rv3_link_destructured_fields import destructured_fields, landing


def check(f, o, a, label, partial):
    x = Trial(destructured_fields, f, o, a)
    b = x.b
    g = landing(b, a)
    assert x.claim[0] == g.steps
    for i in (0, 1, 3):
        x.detach(i)
        n = x.claim[1][i][0]
        m = x.d.marks[n]
        x.reject([(x.d.marks, n, replace(m, role="arrow"))], "role")
        x.reject([(x.d.marks, n, replace(m, endpoints=("elsewhere", None)))], "endpoint")
        if m.lane:
            x.reject([(x.d.marks, n, replace(m, lane=""))], "lost lane")
            x.wording("x.len()", "y.len()", i)
    x.wording(label if partial else "fields moved", "elsewhere", 0)
    x.wording(label, "other.field", 1)
    x.wording("temporary", "reference", 2)
    x.wording(label, "other.field", 3)
    for h in ("definition", "initializer", "use", "operation"):
        x.reject([(x.d.hir, h, [])], "lost " + h)
        x.reject([(x.d.hir, h, x.d.hir[h] * 2)], "duplicate " + h)
    for i, span in ((0, g.initializer[:2]), (3, tuple(b.site(g.final)["span"]))):
        m = x.d.marks[x.claim[1][i][0]]
        for token in (span, (m.binding.start, m.binding.stop)):
            x.reject([(x.d.tokens, m.handle, x.d.tokens[m.handle] - {token})], "lost token")
    src = b.events[g.read]["place"]["local"]
    x.change(g.read, "fields", ["other"])
    x.change(g.read, "place", dict(local=src, projection=[dict(field=1-b.events[g.read]["place"]["projection"][0]["field"])]))
    x.reject([(b.v[src], "product_fields", None)], "lost field count")
    for j in g.steps:
        x.change(j, "type", "Other")
    for j in g.steps[::2]:
        x.change(j, "move_out", [])
        x.change(j, "copy_type", True)
        x.change(j, "place", dict(local=src, projection=[]))
    for j in g.steps[1::2]:
        x.change(j, "op", "Ref")
        x.change(j, "unsize_slice", True)


p = "destructure_assign_parts_1412"
for o, a, label in ((14, 70, "p.a"), (14, 72, "p.b"), (15, 50, "q.a"), (16, 50, "tp.1"),
                    (17, 67, "w.0"), (18, 79, "r.a"), (18, 81, "r.b"), (19, 96, "hold.n")):
    check(p, o, a, label, o not in (14, 18))
q = "edition2024/progen_1906_1127_08_oracle_usable"
check(q, 9, 15, "p.a", False)
check(q, 9, 17, "p.b", False)
check("combos/destr_assign_struct_rest_drops_ignored_rhs_field", 12, 8, "p.a", True)
summary()
