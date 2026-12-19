"""A real RHS reference reaches a named store in a particular arm."""
from observe_case import Trial, replace, summary
from rv3_borrows import issued
from rv3_link_ref_deliveries import ref_deliveries


def check(f, o, n):
    t = Trial(ref_deliveries, f, o, n)
    b = t.b
    i, j = t.claim[0][:2]
    a = b.definition(j)
    q = issued(b, a)
    for ix, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(ix)
        m = b.by_target[target].m
        for key, val in (("end", m.line + 1), ("role", "title"),
                         ("symbols", ("other", "")), ("endpoints", (None, None))):
            t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
        if m.lane:
            t.reject([(b.d.marks, target, replace(m, lane=""))], "erased leg")
        for style, (at, width) in enumerate(bounds):
            cue, phrase = b.by_target[target].words[style][at]
            for replacement in (cue + "Other event.", cue + phrase + " " + cue + phrase):
                words = list(m.words)
                words[style] = words[style].replace(cue + phrase, replacement)
                t.reject([(b.d.marks, target, replace(m, words=words))], "clause " + str(style))
        t.reject([(b.d.tokens, m.handle, set())], "binding and lhs")
    for key in ("operation", "use"):
        t.reject([(b.d.hir, key, [])], key)
    t.reject([(b.site(i), "callsite", [3, 5])], "lhs callsite")
    t.reject([(b.site(a), "callsite", [3, 5])], "rhs callsite")
    t.change(j, "move_out", [])
    t.change(j, "copy_type", not b.events[j]["copy_type"])
    t.change(j, "ordinal", 2)
    t.change(i, "type", "u8")
    t.change(i, "unsize_slice", True)
    t.change(a, "auto_ref", False)
    t.change(a, "type", "u8")
    t.change(q, "store", b.events[i]["place"])
    regions = t.raw["indexed" if b.events[q]["loan"] is not None else "inferred"]
    t.reject([(regions, str(b.events[q]["region"]), "")], "no region")
    t.change(q, "place", dict(b.events[q]["place"], projection=[]))
    loan = b.events[q]["loan"]
    if loan is not None:
        t.reject([(b.raw["loans"][loan], "place", b.events[i]["place"])], "wrong loan")
    return t


def remove(t, key):
    t.reject([(t.b.d.hir, key, [])], "no " + key)


remove(check("cursor_as_mut_main_2023", 6, 50), "cycle")
check("combos/list_cursor_mut_reborrow_loop", 12, 25).wording("On each pass", "After the loop", 0)
check("vfix2_tree_insert_cursor", 7, 24).wording("val < node.val", "val > node.val", 0)
check("vfix2_tree_insert_cursor", 7, 35).wording("is false", "is true", 0)
check("p4_reference_segments", 15, 12).wording("flag is true", "flag is false", 0)
remove(check("p4_reference_segments", 16, 23), "leg")
remove(check("match_guard_assigns_ref_603", 3, 61), "guard")
check("edition2024/chain_assigns_ref_603", 3, 24).wording("matches Some", "matches None", 0)
check("edition2024/chain_assigns_mut_ref_603", 3, 16)
check("edition2024/fubatch2_chain_moves_mut_ref_1068", 3, 17).wording("*q", "*other", 1)
check("fubatch2_guard_copies_ref_1068", 3, 39).wording("through q", "through r", 0)
check("fubatch4_cond_assign_ref_loop_slant", 3, 61).wording("n > 1", "n > 2", 0)
remove(check("p4_iterator_review", 22, 43), "lowered")
summary()
