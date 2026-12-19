"""An initializer must identify the source local, branch, field and end of this let."""
from observe_case import Trial, only, replace, summary
from rv3_link_delayed_transfers import delayed_transfers, supply, timing


def check(f, o, i):
    t = Trial(delayed_transfers, f, o, i)
    b, d = t.b, t.d
    n, l, k = supply(b, i)
    ids, refs, _ = t.claim
    assert ids == (i,) and len(refs) == (2 if b.events[n]["fields"] else 3)
    for j, (pos, *spans) in enumerate(refs):
        t.detach(j)
        m = d.marks[pos]
        for label, val in [("role", "title"), ("end", 999), ("symbols", ("other", "other"))]:
            t.reject([(d.marks, pos, replace(m, **{label: val}))], label)
        if m.lane:
            t.reject([(d.marks, pos, replace(m, lane=""))], "deleted lane")
        for style, (start, count) in enumerate(spans):
            for head, sentence in b.by_target[pos].words[style][start:start+count]:
                words = list(m.words)
                words[style] = words[style].replace(head+sentence, "Missing.")
                t.reject([(d.marks, pos, replace(m, words=words))], "sentence "+str(style))
                if head:
                    words[style] = m.words[style].replace(head, "When wrong is true, ")
                    t.reject([(d.marks, pos, replace(m, words=words))], "arm "+str(style))
    a = b.by_target[refs[0][0]].m
    m = b.by_target[refs[1][0]]
    label = timing(b, i, k, m)
    t.wording("once the let ends on L"+str(label), "once the let ends on L"+str(label+1), 1)
    t.reject([(d.physical, label, 999)], "physical line")
    decl = only(q for q in d.hir["initializer"] if q[6:10] == d.decls[m.m.binding])
    for j in (0, 4, 7, 9, 10):
        edited = list(decl)
        edited[j] += 50000
        t.reject([(d.hir, "initializer", [tuple(edited) if r == decl else r for r in d.hir["initializer"]])],
                 "initializer "+str(j))
    for kind in ("use", "definition", "binding"):
        t.reject([(d.hir, kind, [])], kind)
    left, right = (b.binding(a, h) for h in a.endpoints)
    for key in (left, right):
        token = key.start, key.stop
        t.reject([(d.by_definition, (o, *token), None)], "binding association")
        t.reject([(d.tokens, h, toks-{token}) for h, toks in d.tokens.items() if token in toks], "binding token")
    x, z = b.site(n)["span"]
    t.reject([(d.tokens, h, vals-{q for q in vals if q[0] == x})
              for h, vals in d.tokens.items() if any(r[0] == x for r in vals)], "use token")
    q = b.events[n]
    t.change(n, "copy_type", not q["copy_type"])
    t.change(n, "move_out", [] if q["move_out"] else [999])
    t.change(n, "type", "Other")
    t.change(n, "ordinal", 1)
    t.change(n, "fields", ["other"])
    t.change(i, "type", "Other")
    t.change(i, "unsize_slice", True)
    t.change(i, "successor", [0, 0])
    t.change(i, "op", "Cast")
    t.reject([(b.v[l], "guard_ref", True)], "source guard")
    t.reject([(b.v[k], "needs_drop", not b.v[k]["needs_drop"])], "drop property")
    if q["fields"]:
        t.change(n, "place", dict(local=l, projection=[dict(field=99)]))
        t.reject([(d.members[left], (q["place"]["projection"][0]["field"],), "another")], "field")
        h = a.endpoints[0]
        t.reject([(d.tokens, h, {s for s in d.tokens[h] if s[1] != z})], "field token")
    else:
        orig = only(b.defs[l])
        if q["copy_type"]:
            last = only(j for j in b.kind["ReferenceLastUse"] if b.events[j]["place"] == q["place"]
                        and b.events[j]["at"] == q["at"])
            t.change(last, "also_defines", True)
            t.change(orig, "op", "Use")
        else:
            from rv3_transfers import using
            first = using(b, orig)
            t.change(first, "move_out", [])
            t.change(first, "place", dict(local=b.events[first]["place"]["local"], projection=[]))
            t.change(orig, "type", "Other")
    found = d.by_definition[o, left.start, left.stop]
    if found.local != l:
        j = only(b.defs[found.local])
        loan = only(b.peers(b.events[j]["at"], "Borrow"))
        t.reject([(b.v[found.local], "guard_ref", False)], "guard view")
        t.change(loan, "kind", "Mut")
        t.change(loan, "place", dict(local=l, projection=[]))
        t.change(j, "op", "Use")
        t.reject([(d.hir, "leg", [])], "guard leg")


check("block_break_local_1288", 7, 11)
check("block_break_local_1288", 8, 11)
check("branch_local_ref_value_1453", 3, 23)
check("break_field_out_1280", 16, 11)
check("combos/continue_inside_guarded_match_arm_in_loop", 3, 30)
check("combos/labeled_block_break_value_shadows_outer_name", 8, 6)
check("crfix2_guard_payload_len", 3, 9)
check("crfix2_guard_payload_len", 3, 35)
check("crfix3_guard_arm_label", 3, 42)
check("issue_1909_skipped_tail", 3, 8)
check("nrfix2_operator_calls", 6, 43)
check("rtfix1_rt05_match_at_ref_and_guard", 6, 15)
summary()
