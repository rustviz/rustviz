"""Each operand needs its own supplier and its particular field receipt."""
from observe_case import Trial, only, replace, summary
from rv3_link_prepared_refs import chain, prepared_refs


class Prepared(Trial):
    def check_production(self, full, name, owner, index):
        # The combined reader can have independent proofs of the Ref
        # assignment or the product shape before it reaches this rule.
        prior = {"new contents of binding", "borrow and temporary reference at the lender"}
        done = {j for j in self.claim[0] if any(full.conclusions[q][2] in prior for q in full.reasons[j])}
        left = tuple(j for j in self.claim[0] if j not in done)
        assert index in left and [left, *self.claim[1:]] in full.conclusions, (name, index, done)


def trial(name, owner, n, source, dest, *extras):
    t = Prepared(prepared_refs, name, owner, n)
    b = t.b
    i, a, j, src, kind, via = chain(b, n)
    q = b.events[j]
    w = b.events[i]
    move = b.events[n]
    shape = w["aggregate"]
    last = len(t.claim[1]) - 1
    for k in (0, last):
        t.detach(k)
        ix = t.claim[1][k][0]
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        if m.lane:
            t.reject([(t.d.marks, ix, replace(m, lane=""))], "missing branch")
        if m.binding:
            key = m.binding
            h = only(h for h, label in t.d.columns.items()
                     if label == m.column.partition(".")[0] and b.binding(m, h) == key)
            t.reject([(t.d.tokens, h, t.d.tokens[h] - {(key.start, key.stop)})], "binding token")
            if k == 0:
                x, y = b.site(src)["span"]
                use = only(q[:2] for q in t.d.hir["use"] if q[4] == b.owner and x <= q[0] < q[1] <= y)
                t.reject([(t.d.tokens, m.handle, t.d.tokens[m.handle] - {use})], "use token")
        else:
            t.reject([(t.d.marks, ix, replace(m, symbols=("other", m.symbols[1])))], "function")
    for word in (("to " + source if len(source) == 1 else source), dest, "immutable reference" if q["kind"] == "Shared" else "mutable reference"):
        t.wording(word, "something else", last)
    t.wording(source.removeprefix("*") if kind == "behind" else source, "another", 0)
    for word, cite in extras:
        t.wording(word, "wrong", cite)
    for key in ("initializer", "binding", "argument" if shape["kind"] == "enum" else "member_expr"
                if shape["kind"] == "tuple" or shape.get("fields", ["0"])[0] != "0" else "argument"):
        t.reject([(t.d.hir, key, [])], "missing " + key)
        t.reject([(t.d.hir, key, t.d.hir[key] * 2)], "repeated " + key)
    t.reject([(b.v[w["place"]["local"]]["pattern"], "span", [1, 2])], "pattern")
    t.change(n, "ordinal", shape["arity"])
    t.change(n, "move_out", [])
    t.change(n, "copy_type", not move["copy_type"])
    t.change(n, "place", dict(move["place"], projection=["deref"]))
    t.change(n, "type", "&Other")
    t.change(i, "place", dict(local=0, projection=[]))
    t.change(i, "type", "Other")
    t.change(i, "aggregate", dict(shape, constants=[move["ordinal"]]))
    if shape["kind"] in ("enum", "struct"):
        t.change(i, "aggregate", dict(shape, fields=["other"] * shape["arity"]))
    t.change(a, "op", "Use")
    t.change(a, "auto_ref", not b.events[a]["auto_ref"])
    for origin in {j, src}:
        if b.events[origin]["k"] == "CallResult":
            t.change(origin, "callee", "wrong")
            t.change(origin, "successor", [0, 1])
            t.change(origin, "arity", 19)
            t.reject([(t.d.hir, "application", t.d.hir["application"] * 2)], "ambiguous call")
            continue
        p = b.events[origin]
        regions = b.raw["inferred" if p["loan"] is None else "indexed"]
        t.reject([(regions, str(p["region"]), "")], "missing region")
        t.change(origin, "store", dict(p["store"], projection=["deref"]))
        t.change(origin, "place", dict(p["place"], projection=p["place"]["projection"] + ["deref"]))
        t.change(origin, "kind", "Mut { kind: Default }" if p["kind"] == "Shared" else "Shared")
        if p["loan"] is not None:
            item = t.raw["loans"][p["loan"]]
            t.reject([(item, "store", dict(local=0, projection=[]))], "different loan")
    if kind != "result":
        for key in ("address", "use"):
            t.reject([(t.d.hir, key, [])], "missing " + key)
            t.reject([(t.d.hir, key, t.d.hir[key] * 2)], "repeated " + key)
    if via:
        t.change(via[0], "type", "&Other")
    if q["k"] == "Reservation":
        t.change(via[-1], "place", dict(local=0, projection=[]))
        t.reject([(t.raw["loans"][q["loan"]], "activate", [0, 1])], "activation point")
    if shape.get("adt") == "Option":
        t.change(i, "aggregate", dict(shape, variant=0))


trial("arm_ref_handoff_1333", 3, 8, "s", "Some payload", ("requires mut", 0), ("1 field", 1))
trial("branch_holder_1435", 6, 11, "s", "Some payload", ("L48", 1), ("true", 0), ("true", 1))
trial("branch_holder_1435", 6, 7, "u", "Some payload", ("false", 1))
trial("branch_holder_1435", 12, 8, "s", "Some payload", ("Some arm", 0))
trial("branch_holder_lenders_1404", 9, 17, "s1", "Some payload", ("true", 2))
trial("branch_holder_lenders_1404", 9, 21, "s2", "Some payload", ("else", 2))
trial("branch_holder_lenders_1404", 9, 234, "m1", "Some payload", ("true", 0))
trial("branch_holder_lenders_1404", 9, 250, "s2", "d.a", ("L35", 1))
trial("field_two_lenders_arms_1354", 8, 16, "s2", "t.0", ("t.0", 0), ("L26", 1), ("other than 0", 0))
trial("field_two_lenders_arms_1354", 8, 24, "s2", "t.1", ("t.1", 0), ("0 arm", 1))
trial("coerced_reborrow_end_1369", 9, 14, "*gx4", "h4.r", ("value behind", 0))
trial("coerced_reborrow_end_1369", 10, 14, "*gx5", "Some payload", ("value behind", 0))
trial("combos/enum_mut_ref_moved_into_enum_variant", 10, 10, "*dst", "Buf payload", ("L12", 1))
trial("combos/struct_with_shared_ref_can_be_copy_mut_ref_cannot", 22, 22, "s", "mw.0")
trial("reference_arm_privileges_1962", 14, 13, "**slot", "Exclusive payload", ("L58", 1))
trial("rv3_issues/1662_arms_mixed_kinds_one_lender", 3, 20, "s", "Some payload", ("else branch", 0))
for o, fn, field in ((12, "longest", "h.r"), (14, "longest", "h.0"), (22, "pick", "h.r")):
    trial("known_bugs/1604_field_two_lender_repoint", o, 23, fn, field,
          ("reborrow", 0), (field, 0), ("target of", 1))
trial("shared_ref_holding_mut_loan_1122", 18, 18, "downgrade", "he.r", ("target of", 1))
summary()
