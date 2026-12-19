"""Keep each receipt, dispatch and possible end attached to its own loan."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_link_branch_ends import decision
from rv3_link_o_choiceparts import run
from rv3_transfers import payload


def probe(name, i, n, sibling, *, end, mutable=False):
    reason = ("possible end for a joined or-pattern field" if end
              else "selected Option field lent by an or-pattern")
    x = Trial(run, name, 3, n if end else i, expect=reason)
    b = x.b
    q, e = b.events[i], b.events[n]
    assert q["loan"] == e["loan"] and q["place"] == e["place"]
    for pos, (t, _, _) in enumerate(x.claim[1]):
        x.detach(pos)
        m = b.by_target[t].m
        for key, val in (("end", m.line+1), ("endpoints", m.endpoints[::-1]), ("role", "line")):
            x.reject([(b.d.marks, t, replace(m, **{key: val}))], key)
        if m.lane:
            x.reject([(b.d.marks, t, replace(m, lane=""))], "lane erased")
        for style in (0, 1):
            for u in ("", m.words[style] + " " + m.words[style]):
                words = list(m.words)
                words[style] = u
                x.reject([(b.d.marks, t, replace(m, words=words))], "occurrence " + str(style))
        x.wording("mutable", "exclusive", pos)
    f = str(q["place"]["projection"][0]["field"])
    label = b.root(q["place"]["local"]) + "." + f
    holder = b.root(q["store"]["local"])
    x.wording(label, label[:-1]+str(1-int(f)), int(end))
    for pos in (int(end), int(end)+1):
        x.wording("Some", "None", pos)
        x.wording(holder + " ", "another ", pos)
    if end:
        for before, after in (("possible ", "certain "), (label, "a different field"),
                              ("created for " + holder, "created for other")):
            x.wording(before, after, 0)
    a = issue_store(b, i)
    wrong = dict(local=0, projection=[])
    x.change(a, "type", "&Other")
    x.change(a, "op", "Use")
    x.change(a, "auto_ref", True)
    x.change(i, "kind", "Shared" if mutable else "Mut { kind: Default }")
    x.change(i, "fields", ["7", "0"])
    x.change(i, "store", wrong)
    x.change(sibling, "store", wrong)
    x.change(sibling, "kind", "Shared" if mutable else "Mut { kind: Default }")
    x.change(sibling, "loan", q["loan"])
    x.change(n, "successor", [0, 0])
    x.change(n, "imaginary", True)
    x.change(n, "place", b.events[sibling]["place"])
    x.change(n, "loan", b.events[sibling]["loan"])
    x.reject([(b.raw["loans"][q["loan"]], "store", wrong)], "BorrowSet holder")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "no indexed loan")
    x.reject([(b.raw, "region_exits", [t for t in b.raw["region_exits"]
                                      if t != [e["successor"], q["loan"]]])], "no exit")
    x.reject([(b.v[q["place"]["local"]], "product_fields", 1)], "shape")
    x.reject([(b.v[q["store"]["local"]]["pattern"], "span", [1, 2])], "pattern")
    x.reject([(b.site(sibling), "span", [0, 1])], "sibling span")
    case = payload(b, i)[0]
    read, tag = decision(b, *case[2:4])[1]
    x.change(read, "place", wrong)
    x.change(tag, "input", wrong)
    x.change(tag, "op", "Use")
    x.change(tag, "variants", [])
    x.reject([(b.blocks[case[2]], "checked_targets", [])], "unchecked switch")
    x.reject([(b.blocks[case[3]], "real", False)], "imaginary arm")
    for group in ("case", "payload", "definition", "binding", "use"):
        x.reject([(b.d.hir, group, [])], "no " + group)
    if mutable:
        x.reject([(b.d.hir, "editable", [])], "readonly input")


branch = "or_pattern_if_let_ref_different_places"
arm = "combos/or_pat_ref_mut_consistent_binding_mode"
probe(branch, 17, 61, 19, end=False)
probe(branch, 19, 64, 17, end=True)
probe(arm, 11, 20, 9, end=False, mutable=True)
probe(arm, 9, 18, 11, end=True, mutable=True)
probe("or_pattern_if_let_guard_ref_different_places", 31, 99, 33, end=True)
probe("or_pattern_let_else_ref_different_places", 21, 66, 19, end=False)
probe("or_pattern_while_let_ref_different_places", 19, 64, 17, end=True)
summary()
