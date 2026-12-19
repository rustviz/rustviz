"""Withhold a pattern loan if either the exact place or the reference receipt changes."""
from observe_case import Trial, replace, summary
from rv3_link_o_refheads import head, run


def probe(program, owner, i, shape, node, term, n=None):
    why = ("reference pattern loan ends at its named use" if n is not None
           else "reference pattern on " + shape + " scrutinee")
    x = Trial(run, program, owner, n if n is not None else i, expect=why)
    b = x.b
    a, l, k, pat, via = head(b, i)
    q = b.events[i]
    kind = "immutable" if q["kind"] == "Shared" else "mutable"
    for j, (t, *_) in enumerate(x.claim[1]):
        x.detach(j)
        m = b.by_target[t].m
        for prop, val in (("end", m.end+1), ("role", "title"), ("endpoints", m.endpoints[::-1])):
            x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
        x.wording(kind, "mutable" if kind == "immutable" else "immutable", j)
    if len(term) == 2:
        x.wording(*term, 0)
    else:
        t = x.claim[1][0][0]
        mark = b.by_target[t].m
        for style in (0, 1):
            words = list(mark.words)
            words[style] = words[style].replace(*term[style*2:style*2+2])
            x.reject([(x.d.marks, t, replace(mark, words=words))], "wrong subject")
    x.wording("reference", "value", 1)
    for key in ("definition", "binding", "use", node):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    bad = dict(local=0, projection=[])
    x.change(i, "store", bad)
    x.change(i, "place", bad)
    x.change(i, "kind", "Shared" if kind == "mutable" else "Mut { kind: Default }")
    x.change(a, "op", "Use")
    x.change(a, "type", "other")
    x.change(a, "auto_ref", True)
    x.reject([(b.site(i), "callsite", [0, 1])], "wrong span")
    x.reject([(b.site(i), "macros", [["wrong", "outer"]])], "different expansion")
    x.reject([(b.blocks[q["at"][0]], "real", False)], "imaginary block")
    x.reject([(b.v[l], "ty", "Other")], "source type")
    x.reject([(b.v[k]["pattern"], "span", [0, 1])], "wrong pattern")
    x.reject([(b.v[k], "user", False)], "scratch holder")
    x.reject([(b.v[k], "guard_ref", True)], "guard slot")
    if q["fields"]:
        x.change(i, "fields", ["other"])
    if q["loan"] is not None:
        x.change(i, "region", 999999)
        x.reject([(b.raw["loans"][q["loan"]], "store", bad)], "BorrowSet slot")
    regions = b.raw["indexed" if q["loan"] is not None else "inferred"]
    x.reject([(regions, str(q["region"]), "")], "region")
    if via:
        x.change(via[0], "copy_type", False)
        x.wording("Some", "None", 0)
        x.wording("Some", "None", 1)
    if shape == "whole" and kind == "mutable":
        x.reject([(x.d.hir, "editable", [])], "wrong mutability")
    if shape == "boxed field":
        other, = (j for j in b.kind["Borrow"] if j != i and b.events[j]["place"]["local"] == l)
        x.change(other, "fields", ["different"])
    if shape in ("variant", "boxed field"):
        altered = dict(q["place"], projection=[*q["place"]["projection"][:-1], {"field": 1}])
        assert altered != q["place"]
        if q["loan"] is not None:
            x.reject([(q, "place", altered), (b.raw["loans"][q["loan"]], "place", altered)], "wrong projection")
        else:
            x.change(i, "place", altered)
    if n is None:
        return
    e = b.events[n]
    x.wording("ends", "starts", 2)
    x.change(n, "imaginary", True)
    x.change(n, "successor", [e["at"][0], 0])
    x.reject([(b.raw, "region_exits", [row for row in b.raw["region_exits"]
                                      if row != [e["successor"], q["loan"]]])], "lost region exit")
    if b.site(n)["macros"]:
        x.wording("println!", "print!", 2)
        x.change(next(b.peers(e["at"], "CallResult")), "callee", "other")
        x.change(next(j for j in b.users[k] if b.events[j]["k"] == "Borrow"), "place", bad)
    else:
        x.change(next(b.peers(e["at"], "Assignment")), "place", bad)


nested = "known_bugs/1585_unused_ref_binding_nested_return"
boxed = "combos/match_ref_mut_disjoint_fields_inside_nested_box"
label = "edition2024/assignment_review_p4"
probe(nested, 6, 7, "whole", "match", ("to s.", "to t.", "s borrowed", "t borrowed"))
probe(nested, 8, 7, "whole", "match", ("requires mut on t", "requires mut on a3"))
probe("rv3_issues/1803_letchain_bool_between_refs", 4, 2, "whole", "test", ("to x.", "to y.", "x borrowed", "y borrowed"))
probe("let_ref_deref_reborrow", 3, 3, "dereferenced", "initializer", ("*r", "r"))
probe(boxed, 6, 2, "boxed field", "match", ("bb.a", "bb.b"))
probe(label, 7, 3, "variant", "initializer", ("Label", "Other"))
probe(label, 5, 1, "variant", "initializer", ("*self", "self"), 43)
probe("p4_reference_segments", 24, 1, "variant", "initializer", ("Only", "Other"), 14)
summary()
