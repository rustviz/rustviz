"""Reject the identically spelled receiver of another call or arm."""
from observe_case import Trial, only, replace, summary
from rv3_link_shared_receivers import phases, shared_receivers


def check(name, owner, n):
    t = Trial(shared_receivers, name, owner, n)
    b = t.b
    ph = phases(b, n)
    assert set(t.claim[0]) == set(ph.cuts())
    a, g = t.claim[1]
    for j, (target, *spans) in enumerate((a, g)):
        t.detach(j)
        m = b.d.marks[target]
        for k, v in [("symbols", ("other", "")), ("end", m.end + 1), ("role", "title"),
                     ("handle", "other"), ("endpoints", (m.handle, "other"))]:
            t.reject([(b.d.marks, target, replace(m, **{k: v}))], k)
        for style, (start, count) in enumerate(spans):
            assert count == (2 if b.body == b.owner else 1)
            cue, text = b.by_target[target].words[style][start]
            words = list(m.words)
            words[style] = words[style].replace(cue + text, "Other borrow.")
            t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
            if cue:
                words = list(m.words)
                words[style] = words[style].replace(cue, "When Rust matches Err, ")
                t.reject([(b.d.marks, target, replace(m, words=words))], "condition " + str(style))
    q = b.events[n]
    d = b.d
    m = d.marks[a[0]]
    key = m.binding
    span = tuple(b.site(n)["span"])
    h = m.handle
    u = only(x for x in d.hir["use"] if x[:2] == span and x[4] == b.owner)
    t.reject([(d.tokens, h, d.tokens[h] - {span})], "receiver token")
    t.reject([(d.hir["use"], d.hir["use"].index(u), (*u[:5], 0, 1, *u[7:]))], "receiver binding")
    t.reject([(d.hir, "argument", [])], "written operand")
    t.reject([(d.hir, "application", [])], "method expression")
    t.reject([(d.hir, "definition", [])], "definition")
    t.reject([(d.hir, "binding", [])], "binding type")
    if b.body == b.owner:
        other = next(x for x in d.declared[h] if x != key)
        t.reject([(d.marks, target, replace(d.marks[target], binding=other))
                  for target in (a[0], g[0])], "same column other receiver")
        t.reject([(d.hir["use"], d.hir["use"].index(u),
                   (*u[:5], other.start, other.stop, other.line, other.line, other.name))], "same name other use")
        last = only(b.peers(q["at"], "ReferenceLastUse", dict(local=key.local, projection=[])))
        t.change(last, "also_defines", True)
        t.wording("last direct use", "next direct use", 1)
        t.wording("*" + key.name, key.name, 0)
    else:
        t.reject([(d.hir, "editable", [])], "mutable declaration")
        t.reject([(d.hir, "closure", [])], "closure body")
        t.wording("requires mut on " + key.name, "requires mut on other", 1)
    t.reject([(b.site(n), "callsite", [0, 1])], "source span")
    t.reject([(b.raw["loans"][q["loan"]], "activate", [0, 0])], "activation point")
    t.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "reserved slot")
    t.reject([(b.raw, "region_exits", [])], "return edge")
    t.change(ph.store, "auto_ref", False)
    t.change(ph.move, "ordinal", 2)
    t.change(ph.move, "move_out", [])
    t.change(ph.move, "copy_type", True)
    t.change(ph.move, "place", q["place"])
    t.change(ph.activate, "place", q["store"])
    if len(b.raw["loans"]) > 1:
        t.change(ph.activate, "loan", (q["loan"] + 1) % len(b.raw["loans"]))
    t.change(ph.invoke.result, "callee", "other")
    t.change(ph.invoke.result, "successor", [0, 0])
    t.change(ph.end, "successor", [1, 1])
    t.change(n, "kind", "Shared")
    t.change(n, "place", q["store"])
    t.wording(ph.invoke.function, "other", 1)


for body, issue in [(3, 32), (3, 62), (5, 47), (5, 78), (5, 129), (6, 42), (6, 79)]:
    check("same_name_bindings_1400", body, issue)
check("combos/closure_return_val_drops_closure_locals_only", 4, 25)
check("shapes/v13_s45_closure_returns_local", 4, 4)
check("vfix1_closure_break_in_loop", 4, 59)
check("vfix1_closure_question_owned", 4, 57)
summary()
