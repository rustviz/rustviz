"""Check the exact match test, both legs, the cited operation and its target."""
from observe_case import Trial, only, replace, summary
from rv3_borrows import issue_store, loan_key
from rv3_link_o_boolmatch import choice, run


def check(path, body, n, mode):
    x = Trial(run, path, body, n, expect=mode + " on Boolean match outcome")
    b = x.b
    i = x.claim[0][0]
    e = b.events[i]
    head, lane, via = choice(b, i)
    read = via[0]
    test = b.events[read]
    block = b.blocks[test["at"][0]]
    for j, (num, *_) in enumerate(x.claim[1]):
        x.detach(j)
        m = b.by_target[num].m
        for attr, bad in (("role", "fn"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                          ("words", [s + " " + s for s in m.words])):
            x.reject([(x.d.marks, num, replace(m, **{attr: bad}))], attr)
        if m.lane:
            x.reject([(x.d.marks, num, replace(m, lane=""))], "erased leg")
            x.reject([(b.d.stroke_lanes, m.id, "1.1/2.2")], "wrong stroke")
        x.wording(head, "", j)
        x.wording(" is true" if head.endswith("true, ") else " is false",
                  " is false" if head.endswith("true, ") else " is true", j)
    x.reject([(block, "checked_targets", [])], "no checked switch")
    x.reject([(block, "tested", dict(local=0, projection=[]))], "different scrutinee")
    x.reject([(block, "switch", [])], "no test")
    x.reject([(x.d.hir, "match", [])], "no HIR match")
    x.reject([(x.d.hir, "arm", [])], "no HIR arm")
    leg = b.d.legs[b.owner, lane]
    x.reject([(b.d.legs, (b.owner, lane), (*leg[:8], leg[8]+1, *leg[9:]))], "pattern mismatch")
    x.change(read, "ordinal", 1)
    x.change(read, "type", "u8")
    x.change(read, "op", "Call")
    x.change(read, "copy_type", False)
    a, z = b.site(read)["span"]
    use = only(h for h in x.d.hir["use"] if h[4] == b.owner and a < h[0] < h[1] == z)
    x.reject([(x.d.hir, "use", [h for h in x.d.hir["use"] if h != use])], "wrong Boolean use")
    x.reject([(x.d.hir, "definition", [h for h in x.d.hir["definition"] if h[:2] != use[5:7]])],
             "wrong Boolean declaration")
    if len(via) > 1:
        x.change(via[1], "op", "Use")
    if e["k"] in ("Borrow", "LoanEnd"):
        u = only(v for v in b.kind["Borrow"] if loan_key(b.events[v]) == loan_key(e))
        q = b.events[u]
        write = issue_store(b, u)
        x.change(u, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
        x.change(u, "store", dict(local=0, projection=[]))
        x.change(write, "op", "Use")
        x.change(write, "type", "&Other")
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "empty region")
        x.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "wrong loan")
        if e["k"] == "LoanEnd":
            x.change(i, "successor", [0, 0])
            x.reject([(b.raw, "region_exits", [r for r in b.raw["region_exits"]
                                               if r != [e["successor"], q["loan"]]])], "missing exit")
        if mode.startswith("formatter"):
            x.reject([(b.site(i), "macros", [])], "wrong macro")
    if e["k"] == "ReferenceLastUse":
        x.change(i, "also_defines", True)
        x.reject([(b.v[e["place"]["local"]], "ref", False)], "not a reference")
        x.wording("last direct use", "first direct use", 0)
    if e["k"] == "DropSite":
        for prop in ("drop_live", "glue", "tracked"):
            x.change(i, prop, False)
        x.change(i, "initialized", [])
        x.change(i, "normal", [0, 0])
        x.reject([(b.v[e["place"]["local"]], "needs_drop", False)], "no destructor")
        r = only(v for v in b.raw["runtime"] if v["at"] == e["at"] and not v["cleanup"])
        x.reject([(r, "type", "Other")], "wrong runtime type")
        x.reject([(r, "glue", False)], "runtime has no glue")
        if r["guard"]:
            flag = r["guard"]
            x.reject([(flag, "on", flag["off"])], "wrong flag polarity")
        x.wording("drop", "keep", 0)
    if e["k"] == "ScopeEnd":
        x.reject([(b.site(i), "ends_slot", 0)], "unrelated storage end")
        x.wording("scope", "view", 0)
    return x


match = "branch_legs_table_review_1866"
check(match, 6, 8, "last reference use")
check(match, 6, 11, "loan end").wording("push", "pop", 0)
check(match, 6, 15, "call borrows").wording("len", "other", 0)
check(match, 6, 24, "formatter borrows").wording("println!", "print!", 0)
check("field_write_through_ref_column", 11, 63, "last reference use")
check("branch_holder_1435", 6, 4, "borrow starts").wording("immutable", "mutable", 0)
check("p4_conditional_joins", 11, 4, "binding receives reference").wording("kept", "missing", 0)
check("p4_conditional_joins", 11, 8, "scope ends")
check("p4_conditional_joins", 11, 9, "whole value dropped")
check("exit_after_nested_reinit_1135", 6, 89, "whole value dropped")
check("known_bugs/1796_dead_loan_maybe_repoint", 4, 24, "replacement drop")
check("edition2024/let_chain_join_before_if_1460", 8, 38, "guarded replacement drop")
summary()
