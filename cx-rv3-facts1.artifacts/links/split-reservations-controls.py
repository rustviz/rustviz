"""Remove either cut, the shared loan end or the intervening normal edge."""
from observe_case import Trial, only, replace, summary
from rv3_link_split_reservations import span, split_reservations


def check(f, o, i):
    t = Trial(split_reservations, f, o, i)
    b, d = t.b, t.d
    p, via = span(b, i)
    ids, refs, _ = t.claim
    assert ids == p.cuts() and len(refs) == 2 and p.end not in ids
    for r, (pos, *spans) in enumerate(refs):
        t.detach(r)
        m = d.marks[pos]
        for prop, val in [("role", "title"), ("end", 999), ("symbols", ("other", "other"))]:
            t.reject([(d.marks, pos, replace(m, **{prop: val}))], prop)
        for style, (start, size) in enumerate(spans):
            for head, text in b.by_target[pos].words[style][start:start+size]:
                words = list(m.words)
                words[style] = words[style].replace(head+text, "Another action.")
                t.reject([(d.marks, pos, replace(m, words=words))], "sentence "+str(style))
        if r == 0 or not p.method():
            j = only(k for k, v in enumerate(d.marks) if v.role == "call" and v.handle == m.handle
                     and v.line == m.line)
            for name, val in [("role", "dot"), ("hit", None), ("line", 999), ("words", ["Other.", "Other."])]:
                t.reject([(d.marks, j, replace(d.marks[j], **{name: val}))], "call "+name)
    m = b.by_target[refs[0][0]].m
    key = m.binding
    token = key.start, key.stop
    t.reject([(d.by_definition, (o, *token), None)], "binding")
    t.reject([(d.tokens, h, vs-{token}) for h, vs in d.tokens.items() if token in vs], "definition token")
    t.reject([(d.hir, "use", [])], "use")
    t.reject([(b.v[key.local], "guard_ref", True)], "guard")
    if b.events[i]["fields"]:
        t.reject([(d.hir, "field", [])], "field")
    e = b.events[i]
    c = p.invoke
    t.change(i, "fields", ["wrong"])
    t.change(p.store, "auto_ref", False)
    t.change(p.store, "unsize_slice", True)
    t.change(p.move, "ordinal", 3)
    t.change(p.move, "copy_type", True)
    t.change(p.move, "move_out", [])
    t.change(p.move, "type", "Other")
    t.change(p.activate, "at", e["at"])
    t.change(p.activate, "place", dict(local=0, projection=[]))
    t.change(c.result, "arity", 4)
    t.change(c.result, "callee", "other")
    t.reject([(c.block, "cleanup", True)], "cleanup")
    t.reject([(c.block, "call_source", "Other")], "call source")
    if p.method():
        t.reject([(c.block, "method", False)], "method")
    t.reject([(b.raw["loans"][e["loan"]], "activate", e["at"])], "activation")
    t.reject([(b.raw["indexed"], str(e["region"]), "{}")], "region")
    t.reject([(b.blocks[e["at"][0]], "targets", [])], "edge")
    t.reject([(b.blocks[e["at"][0]], "real", False)], "real path")
    t.change(via[0], "successor", [0, 0])
    t.reject([(c.block["arguments"][0], "span", [0, 1])], "receiver")
    t.reject([(d.hir, "application", [])], "written invocation")
    first = next((j for j in via if b.events[j]["k"] == "Borrow"), None)
    if first is not None:
        q = b.events[first]
        t.reject([(b.raw["indexed"], str(q["region"]), "{}")], "inner loan")
        t.change(first, "kind", "Mut { kind: Default }")
        if b.root(q["store"]["local"]):
            t.reject([(d.hir, "address", [])], "alias address")
            t.change(via[-1], "ordinal", 2)


check("p4_reference_segments", 28, 2)
check("reference_arm_privileges_1962", 15, 2)
check("reference_two_phase_reservation_1861", 7, 2)
check("reference_two_phase_reservation_1861", 12, 2)
check("stored_inputs_1888", 7, 25)
check("rv3_part_loan_titles", 24, 9)
summary()
