"""Loss of a tracked loan while its region continues at the next point."""
from observe_case import Trial, replace, summary
from rv3_inventory import region_points
from rv3_link_o_tracking import loss, origin, run


def check(name, owner, n, cause):
    a = Trial(run, name, owner, n, expect="loan tracking ends at " + cause)
    b = a.b
    e = b.events[n]
    i, w, *rest = origin(b, n)
    q = b.events[i]
    edit, why = loss(b, n)
    target = a.claim[1][0][0]
    marks = a.d.marks
    m = marks[target]
    l = e["place"]["local"]
    a.detach(0)
    for attr, val in (("end", m.line + 1), ("role", "arrow"), ("endpoints", (m.handle, m.handle)),
                      ("binding", replace(m.binding, stop=0))):
        a.reject([(marks, target, replace(m, **{attr: val}))], attr)
    a.wording("lifetime continues.", "lifetime ends.")
    a.wording("reborrow’s", "original borrow’s")
    a.wording("old " if edit else "through " + m.binding.name, "another ")
    for j, old in enumerate(("eassigning " if edit else "Rust stops tracking",
                             "racking through the old" if edit else "oan tracking")):
        words = list(m.words)
        words[j] = words[j].replace(old, "changed")
        a.reject([(marks, target, replace(m, words=words))], "wrong effect " + str(j))
        words = list(m.words)
        words[j] = words[j].replace("The reborrow’s", "When absent is true, the reborrow’s")
        a.reject([(marks, target, replace(m, words=words))], "split path " + str(j))
    a.change(n, "place", dict(local=l, projection=[]))
    a.change(n, "successor", [e["at"][0], e["at"][1] + 2])
    a.change(n, "imaginary", True)
    a.change(i, "store", dict(local=0, projection=[]))
    a.change(i, "region", 999999)
    a.change(w, "type", "&mut Other")
    a.change(w, "op", "Use")
    a.reject([(b.raw["loans"][q["loan"]], "place", dict(local=0, projection=[]))], "other loan")
    a.reject([(b.raw["vars"][l], "immutable_ref", True)], "immutable base")
    a.reject([(b.raw, "region_exits", [*b.raw["region_exits"], [e["successor"], q["loan"]]])], "region ends")
    indexed = b.raw["indexed"]
    key = str(q["region"])
    for when in (q["at"], e["at"], e["successor"]):
        value = ", ".join("bb%d[%d]" % pt for pt in region_points(indexed[key]) if list(pt) != when)
        a.reject([(indexed, key, value)], "break region membership")
    if rest:
        act, send, *pack = rest
        a.change(act, "place", dict(local=0, projection=[]))
        a.change(send, "type", "usize")
        a.reject([(a.raw["loans"][q["loan"]], "activate", q["at"])], "wrong activation")
        if pack:
            a.change(pack[0], "aggregate", dict(b.events[pack[0]]["aggregate"], name="Other"))
    hir = b.d.hir
    key = m.binding
    a.reject([(hir, "definition", [v for v in hir["definition"] if v[:2] != (key.start, key.stop)])],
             "lost definition")
    if edit:
        a.change(why[0], "place", dict(local=0, projection=[]))
        a.change(why[0], "type", "&i32")
        a.change(why[1], "copy_type", True)
        a.reject([(hir, "operation", [v for v in hir["operation"] if v != edit])], "other write")
        a.reject([(hir, "use", [u for u in hir["use"] if u[:2] != edit[6:8]])], "wrong LHS")
    else:
        a.change(why[0], "place", dict(local=0, projection=[]))
        a.reject([(b.site(n), "ends_slot", 0)], "other storage")
    return a


check("assign_block_reborrow_1486", 3, 51, "storage death")
check("assign_block_reborrow_1486", 5, 17, "storage death")
x = check("assign_branch_reborrow_holder_1482", 11, 60, "storage death")
x.wording("When c is true", "When c is false")
x = check("vfix2_block_reborrow_base_dies", 6, 10, "storage death")
x.reject([(x.d.hir, "field", [])], "other field column")
check("p4_reference_segments", 31, 12, "reassignment")
check("known_bugs/1621_two_phase_reborrow", 4, 107, "reassignment")
check("combos/list_cursor_mut_reborrow_loop", 12, 26, "reassignment")
x = check("vfix2_tree_insert_cursor", 7, 36, "reassignment")
x.wording("is false", "is true")
summary()
