"""A holder, its pointee and the reference supplied to the write."""
from observe_case import Trial, replace, summary
from rv3_link_referents import referents


class Write(Trial):
    def __init__(self, name, owner, index):
        # ReferentWrite is derived by the inventory, separately from
        # the exported Assignment. Corrupt the derived half in isolation.
        self.patch = {"event": None}

        def run(b):
            if self.patch["event"]:
                b.events[index] = dict(b.events[index], **self.patch["event"])
            referents(b)

        super().__init__(run, name, owner, index)

    def effect(self, **kwargs):
        self.reject([(self.patch, "event", kwargs)], "referent " + next(iter(kwargs)))

    def check_production(self, all_rules, name, owner, index):
        # The assignment itself may already have a dedicated RHS proof.
        put, write = self.claim[0]
        assert write == index
        claims = [all_rules.conclusions[k] for k in all_rules.reasons[index]]
        assert len(claims) == 1 and claims[0][1:] == self.claim[1:]
        assert claims[0][0] in ((write,), (put, write)) and all_rules.reasons[put]


def check(f, o, n, rhs, moved, label, *, loan=None, field=False):
    t = Write(f, o, n)
    w, _ = t.claim[0]
    for j, (i, *_) in enumerate(t.claim[1]):
        t.detach(j)
        m = t.d.marks[i]
        t.reject([(t.d.marks, i, replace(m, role="fn"))], "role")
        t.reject([(t.d.marks, i, replace(m, endpoints=("other", None)))], "endpoint")
    t.wording(label, "other", 0)
    t.effect(successor=[0, 0])
    t.change(w, "successor", [0, 0])
    t.change(w, "unsize_slice", True)
    t.effect(place=dict(t.b.events[n]["place"], projection=[]))
    t.change(w, "place", dict(t.b.events[w]["place"], projection=["deref", "deref"]))
    for j in (w, rhs, moved):
        t.change(j, "type", "Other")
    t.change(moved, "move_out", [])
    t.change(moved, "copy_type", not t.b.events[moved]["copy_type"])
    t.change(moved, "ordinal", 1)
    t.reject([(t.b.site(rhs), "callsite", [1, 2])], "wrong RHS")
    for key in ("use", "operation", "parameter" if loan is None else "address"):
        t.reject([(t.d.hir, key, [])], "missing " + key)
        t.reject([(t.d.hir, key, t.d.hir[key] * 2)], "duplicate " + key)
    if field:
        t.change(w, "fields", ["other"])
        t.effect(place=dict(t.b.events[n]["place"], projection=["deref", dict(field=4)]))
        t.reject([(t.d.hir, "field", [])], "no field")
    if loan is not None:
        t.change(loan, "kind", "Shared")
        t.change(loan, "region", 99997)
        t.change(loan, "place", dict(local=0, projection=[]))
    return t


a = check("advanced_deref", 3, 16, 14, 17, "*z", loan=4)
a.wording("to c", "to d", 1)
a.change(7, "region", 99997)
a.change(9, "place", dict(local=1, projection=["deref"]))
b = check("advanced_deref3", 3, 21, 17, 22, "*b", loan=4)
b.wording("through b", "through c", 1)
c = check("alias_d_slot_raw", 3, 8, 3, 9, "*second")
d = check("borrow_into_element", 6, 10, 7, 11, "h.r", field=True)
e = check("borrow_stored_through_local_ref", 11, 27, 25, 28, "ri.r", field=True, loan=15)
e.wording("o.inner.r", "o.r", 1)
e.change(15, "fields", ["outer"])
f = check("copy_write_contract_1966", 7, 35, 33, 36, "*alias", loan=28)
f.wording("On each pass", "On exit", 0)
g = check("mut_ref_to_ref_write_end_904", 7, 28, 26, 29, "*p", loan=4)
g.wording("e.len() > 0", "e.len() < 0", 0)
k = g.claim[1][1][0]
g.reject([(g.d.marks, k, replace(g.d.marks[k], lane=""))], "missing referent lane")
h = check("store_through_ref_arrows_1353", 5, 7, 3, 8, "*dst")
summary()
