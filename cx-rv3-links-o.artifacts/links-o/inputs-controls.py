"""Inputs carried by an rvalue, or an autoref on a reused column."""
from observe_case import Trial, replace, summary
from rv3_link_o_inputs import run, token
from rv3_observe import LEND, READS, only

WHY = "last direct use at a resolved rvalue input"


def check(name, owner, index):
    a = Trial(run, name, owner, index, expect=WHY)
    b = a.b
    e = b.events[index]
    l = e["place"]["local"]
    i = only(b.peers(e["at"], "Assignment"))
    w = b.events[i]
    t = a.claim[1][0][0]
    marks = a.d.marks
    m = marks[t]
    u = token(b, index, m)
    h = m.handle
    hir = a.d.hir
    a.detach(0)
    for attr, value in (("role", "arrow"), ("end", m.end + 1), ("line", m.line + 1),
                        ("endpoints", (h, h)), ("binding", replace(m.binding, start=0))):
        a.reject([(marks, t, replace(m, **{attr: value}))], attr)
    a.wording("ast direct use of", "ast indirect use of")
    a.wording("ast direct use of", "irst direct use of")
    a.wording(" " + m.column + ".", " another.")
    for j, old in enumerate(("This is the last direct", "Last direct")):
        words = list(m.words)
        words[j] = words[j].replace(old, "When missing is false, " + old.lower())
        a.reject([(marks, t, replace(m, words=words))], "wrong path " + str(j))
    a.reject([(hir, "use", [v for v in hir["use"] if v != u])], "no HIR read")
    a.reject([(hir, "definition", [d for d in hir["definition"] if d[:2] != u[5:7]])], "no definition")
    a.reject([(a.d.tokens, h, a.d.tokens[h] - {u[:2], u[5:7]})], "no supporting token")
    a.reject([(a.d.declared, h, [d for d in a.d.declared[h] if d != m.binding])], "lost declaration")
    a.reject([(a.raw["vars"][l], "ref", False)], "non-reference")
    a.reject([(a.raw["vars"][l], "guard_ref", True)], "guard")
    a.change(index, "also_defines", True)
    a.change(index, "place", dict(local=l, projection=["deref"]))
    a.change(index, "place", dict(local=0, projection=[]))
    a.change(i, "type", "u8")
    a.change(i, "op", "Use")
    a.change(i, "place", dict(local=0, projection=[]))
    a.change(i, "successor", [0, 0])
    if w["op"] != "Ref":
        a.change(i, "input", dict(local=0, projection=[]))
        a.change(i, "input", dict(local=l, projection=[{"field": 0}]))
        a.change(i, "input", dict(local=l, projection=[] if w["input"]["projection"] else ["deref"]))
    if w["op"] == "Discriminant":
        block = b.blocks[e["at"][0]]
        r = only(b.peers(block["end"], READS, w["place"]))
        a.change(r, "op", "Call")
        a.change(r, "ordinal", 1)
        a.change(r, "copy_type", False)
        a.change(i, "variants", [])
        a.reject([(block, "tested", e["place"])], "different operand tested")
        a.reject([(block, "switch", [["999", 0]])], "wrong discriminant")
    if w["op"] == "Ref":
        assert not b.binding(m, h)
        rival = only(key for key in a.d.declared[h] if key != m.binding)
        other = (u[0] + 10, u[1] + 10, *u[2:5], rival.start, rival.stop, *u[7:])
        a.reject([(hir, "use", [*hir["use"], other])], "two definitions read on one row")
        a.change(i, "auto_ref", False)
        j = only(b.peers(e["at"], LEND))
        q = b.events[j]
        a.change(j, "place", e["place"])
        a.change(j, "loan", 0)
        a.change(j, "store", e["place"])
        a.change(j, "region", 999999)
        a.reject([(a.raw["loans"][q["loan"]], "place", e["place"])], "mismatched loan origin")
        if q["k"] == "Reservation":
            at = b.blocks[q["at"][0]]["end"]
            act = only(b.peers(at, "Activation", q["place"]))
            move = only(b.peers(at, "Move", q["store"]))
            a.change(act, "loan", 0)
            a.change(move, "ordinal", 2)
            a.change(move, "type", "&u8")
            a.reject([(a.raw["loans"][q["loan"]], "activate", e["at"])], "wrong activation")


check("alias_d_slot_raw", 5, 55)
check("repoint_review", 16, 6)
check("rv3_return_provenance", 19, 89)
check("vec_closure_cleanup_1779", 9, 2)
check("same_name_bindings_1400", 3, 34)
check("assign_branch_reborrow_holder_1482", 3, 50)
summary()
