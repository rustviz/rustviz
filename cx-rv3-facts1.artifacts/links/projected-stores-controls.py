"""Challenge only the exact store in a projected Ref instruction."""
from observe_case import Trial, only, replace, summary
from rv3_borrows import issued
from rv3_link_projected_stores import projected_stores


def store(f, o, a, kind):
    t = Trial(projected_stores, f, o, a)
    b, d = t.b, t.d
    indices, citations, why = t.claim
    i = issued(b, a)
    assert indices == (a,) and kind in why and not b.reasons[i]
    w, q = b.events[a], b.events[i]
    k = w["place"]["local"]
    for j, (target, *span) in enumerate(citations):
        t.detach(j)
        m = d.marks[target]
        for attr, val in (("role", "line"), ("end", m.end + 1)):
            t.reject([(d.marks, target, replace(m, **{attr: val}))], attr)
        for style, (n, _) in enumerate(span):
            head, body = b.by_target[target].words[style][n]
            words = list(m.words)
            words[style] = words[style].replace(head + body, "Different receipt.")
            t.reject([(d.marks, target, replace(m, words=words))], "citation " + str(style))
    for attr, val in (("op", "Use"), ("type", "&Other"), ("place", q["place"]),
                      ("constant", True), ("input", q["place"]), ("unsize_slice", True),
                      ("fields", ["6"]), ("repr", dict(w["repr"], glue=True)), ("successor", [0, 4])):
        t.change(a, attr, val)
    for attr in ("needs_drop", "guard_ref", "arg", "ref", "immutable_ref", "copy_type"):
        t.reject([(b.v[k], attr, not b.v[k][attr])], "slot " + attr)
    t.reject([(b.blocks[w["at"][0]], "cleanup", True)], "unwind")
    t.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    t.change(i, "store", q["place"])
    t.change(i, "place", dict(q["place"], projection=[{"field": 998}]))
    if q["loan"] is not None:
        t.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "mismatched issue")
    data = "indexed" if q["loan"] is not None else "inferred"
    t.reject([(b.raw[data], str(q["region"]), "")], "unavailable reference")
    x, y = b.site(i)["span"]
    jump = (x-1, y+1, 1, 1, b.owner, -1, -1, "break")
    t.reject([(d.hir, "jump", [*d.hir["jump"], jump])], "block result")
    if "field" in kind:
        for key in ("field", "use", "address"):
            t.reject([(d.hir, key, [])], key)
        t.change(i, "fields", ["wrong"] * len(q["fields"]))
        if "adjusted" in kind:
            from rv3_link_o_reffields import supplied
            c, _, (_, _, j, stage, arg) = supplied(b, i, a)
            t.change(stage, "auto_ref", not b.events[stage]["auto_ref"])
            t.change(arg, "move_out", [])
            t.change(j, "store", q["store"])
    elif "checked" in kind:
        for key in ("operation", "use"):
            t.reject([(d.hir, key, [])], key)
        index = only(p["index"] for p in q["place"]["projection"] if "index" in p)
        init = only(b.defs[index])
        t.change(init, "type", "u8")
        t.change(init, "usize", None)
        t.reject([(b.blocks[b.events[init]["at"][0]], "checked", False)], "no bounds check")
    else:
        from rv3_link_o_extended import source
        c, _, text = source(b, i)
        t.change(c.result, "callee", "Other::new")
        t.change(c.result, "repr", dict(b.events[c.result]["repr"], glue=False))
        t.reject([(d.hir, "address", [])], "absent address")
        if kind == "named":
            assert len(citations) == 3
            t.reject([(d.hir, "initializer", [])], "different let")
            t.wording("immutable reference", "mutable reference", 2)
        else:
            assert len(citations) == 2
    return t


temp = "branch_extended_temp_1397"
box = "combos/disjoint_fields_through_nested_box_vs_custom_deref"
store(temp, 9, 7, "named").wording("c is true", "c is false", 0)
store(temp, 13, 6, "private").wording("c is true", "c is false", 1)
store("field_mut_borrow_through_ref", 10, 36, "field").wording("p.inner.v", "p.v", 0)
store("field_read_through_ref", 19, 6, "field").wording("self.label", "other.label", 0)
store(box, 19, 2, "field").wording("self.0", "self.1", 0)
store(box, 20, 64, "adjusted field").wording("conversion", "index", 0)
store("field_read_through_ref", 22, 67, "adjusted field").wording("look", "see", 0)
store("aggregate_operand_loans_1657", 23, 35, "checked").wording("data", "datum", 0)
store("array_elem_mut_ref_1319", 7, 14, "checked").wording("behind", "within", 0)
store("aggregate_hold_end_1941", 12, 40, "checked").wording("read", "eat", 0)
store("known_bugs/1632_extend_field_loan", 11, 16, "checked").wording("p2.0", "p2.1", 0)
summary()
