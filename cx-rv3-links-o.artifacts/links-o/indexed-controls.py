"""Break the HIR index, its MIR bounds check, the Ref and the NLL edge separately."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import formatting_macro, issue_store, loan_key
from rv3_link_o_indexed import element, run


def check(path, owner, n, reason, word):
    x = Trial(run, path, owner, n, expect=reason)
    b = x.b
    e = b.events[n]
    i = only(j for j in b.kind["Borrow"] if loan_key(b.events[j]) == loan_key(e))
    q = b.events[i]
    a = issue_store(b, i)
    l = q["place"]["local"]
    checked, shape = element(b, i)
    h, lt, test, compare, diagnostic, *rest = checked
    block = b.blocks[b.events[h]["at"][0]]
    assert x.claim[0] == (n,)
    for pos, (target, *_) in enumerate(x.claim[1]):
        m = b.by_target[target].m
        x.detach(pos)
        for k, v in (("role", "call"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                     ("words", [s + " " + s for s in m.words])):
            x.reject([(x.d.marks, target, replace(m, **{k: v}))], k)
    x.wording(word, "different place", 0)
    x.reject([(x.d.hir, "operation", [])], "no HIR subscript")
    x.reject([(x.d.hir, "use", [])], "wrong base")
    x.reject([(x.d.hir, "definition", [])], "no declaration")
    x.reject([(b.v[l], "ty", "[Other; 8]")], "wrong element type")
    x.reject([(b.site(h), "span", [0, 1])], "unrelated subscript")
    x.reject([(block, "checked_targets", [])], "wrong assertion")
    x.change(h, "op", "Cast")
    x.change(h, "constant", False)
    x.change(h, "type", "u32")
    x.change(lt, "operator", "Gt")
    x.change(test, "op", "Call")
    x.change(compare, "ordinal", 3)
    x.change(diagnostic, "ordinal", 3)
    if rest:
        x.change(rest[2], "operator", "Not")
        x.change(rest[3], "place", q["store"])
    else:
        x.change(lt, "usize", 0)
        x.change(h, "usize", 99999)
    x.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    if q["fields"]:
        x.reject([(x.d.hir, "field", [])], "no field selection")
        x.change(i, "fields", list(q["fields"][:-1]))
    if q["loan"] is None:
        x.reject([(b.raw["inferred"], str(q["region"]), "")], "inferred region")
    else:
        x.change(i, "region", 99999)
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "indexed region")
        x.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "wrong loan")
    if formatting_macro(b, i):
        x.reject([(b.site(i), "macros", [])], "not formatting")
        x.change(a, "auto_ref", False)
        x.wording("println!", "print!", 0)
    if n != i:
        x.wording(" ends", " continues", 0)
        if q["loan"] is not None:
            x.change(n, "imaginary", True)
            x.change(n, "successor", [0, 0])
            x.reject([(b.raw, "region_exits", [r for r in b.raw["region_exits"]
                                               if r != [e["successor"], q["loan"]]])], "wrong exit")
    return x


start = "borrow starts on checked index projection"
end = "continuous indexed borrow ends"
fmt = "checked indexed formatting input"
receive = "indexed reference delivered to binding"
check("array_of_mut_refs_1330", 8, 20, fmt, "indexed element of k")
check("array_of_mut_refs_1330", 8, 63, end, "indexed element of k")
check("rv3_facts_untracked_loans", 13, 297, fmt, "*bytes")
check("edition2024/assignment_review_p4", 13, 32, fmt, "*boxed_array")
check("borrow_elem_vec_of_refs_894", 5, 15, receive, "indexed element").wording("immutable", "mutable", 1)
check("ref_write_through_local_mut_ref_1361", 17, 26, end, "created for el")
check("array_elem_mut_ref_1319", 7, 13, start, "value behind")
check("aggregate_hold_end_1941", 12, 37, "call borrows checked indexed place", "copy.0").wording("read", "see", 0)
check("aggregate_hold_end_1941", 12, 38, end, "value behind")
check("mixed_stored_loans_exit_1884", 3, 24, start, "pair.0[…].1")
check("mixed_stored_loans_exit_1884", 3, 57, end, "pair.0[…].1")
check("mixed_stored_loans_exit_1884", 4, 102, end, "pair.0[…].0").wording("is false", "is true", 0)
check("known_bugs/projected_receiver_loans_1898", 7, 24, start, "indexed element of b").wording(
    "In the else branch", "In the then branch", 0)

# Two distinct indices share a generic caption on the same mark.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "crfix2_repeat_array_slot.rs.z")
b = Body(d, d.bodies[3], list(pointer_targets(d)))
run(b)
assert all(not b.reasons[n] for n in (32, 33, 47, 48))

# The shared call reader requires both clauses. This rule must never
# take over an isolated start or end on the same split hover.
d = rb.Drawing(folder, folder / "p4_direct_holders.rs.z")
b = Body(d, d.bodies[22], list(pointer_targets(d)))
run(b)
assert all(not b.reasons[n] for n in (45, 46, 62, 63))
summary()
