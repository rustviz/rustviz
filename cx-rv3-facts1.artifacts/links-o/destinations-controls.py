"""Every loan needs a separate receipt on the very same NLL edge."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import issue_store
from rv3_link_o_destinations import child, role, run
from rv3_words import clauses


def trial(name, owner, n, shape):
    x = Trial(run, name, owner, n, expect="end identified by reborrow destination, " + shape)
    b = x.b
    ids, hits, _ = x.claim
    assert ids == (n,)
    pos, left, right = hits[0]
    m = x.d.marks[pos]
    x.detach(0)
    for key, value in (("role", "call"), ("end", m.end+1), ("endpoints", m.endpoints[::-1])):
        x.reject([(x.d.marks, pos, replace(m, **{key: value}))], key)
    for style, (k, _) in enumerate((left, right)):
        seq = list(clauses(m.words[style]))
        for new in ([], [seq[k], seq[k]], ["On this path, " + seq[k]]):
            text = list(m.words)
            text[style] = " ".join(seq[:k] + new + seq[k+1:])
            x.reject([(x.d.marks, pos, replace(m, words=text))], "count or path " + str(style))
    x.wording("immutable borrow", "mutable borrow", 0)
    x.wording(" ends", " starts", 0)
    e = b.events[n]
    for j in b.peers(e["at"], "LoanEnd", e["place"]):
        q = b.events[j]
        if q["successor"] != e["successor"]:
            continue
        suffix, steps = role(b, j, b.by_target[pos])
        i, a = steps[:2]
        assert a == issue_store(b, i)
        x.change(j, "place", dict(local=0, projection=[]))
        x.change(j, "successor", [0, 0])
        x.change(j, "imaginary", True)
        x.change(i, "kind", "Mut { kind: Default }")
        x.change(i, "store", dict(local=0, projection=[]))
        x.change(i, "region", 999999)
        x.change(a, "op", "Use")
        x.reject([(x.raw["loans"][q["loan"]], "place", b.events[i]["store"])], "wrong loan")
        x.reject([(x.raw, "region_exits", [r for r in x.raw["region_exits"]
                                           if r != [q["successor"], q["loan"]]])], "exit missing")
        if suffix == " for formatting":
            x.reject([(b.site(i), "macros", [])], "detached formatter")
            continue
        start, stop = b.site(i)["span"]
        hir = x.d.hir
        x.reject([(hir, "address", [r for r in hir["address"] if r[:2] != (start, stop)])], "no address")
        x.reject([(hir, "use", [u for u in hir["use"] if not start < u[0] < u[1] <= stop])], "no use")
        if suffix.startswith(" created for "):
            continue
        borrow, stage = child(b, i, a)
        x.change(borrow, "place", b.events[i]["place"])
        x.change(stage, "op", "Use")
        x.change(stage, "type", "&()")
        x.change(steps[4], "copy_type", False)
        if suffix.startswith(" used for "):
            x.change(steps[4], "ordinal", 99999)
        else:
            x.change(stage, "auto_ref", False)
            if b.events[steps[5]]["op"] == "Use":
                x.reject([(hir, "operation", [])], "no assignment")
            else:
                x.change(steps[4], "ordinal", 99999)
    return x


x = trial("alias_d_capture", 8, 119, "slot")
x.wording("for h.r", "for h.n", 0)
x.wording("created for x", "created for y", 0)
x = trial("borrow_struct_overwrite_whole", 16, 99, "slot")
x.wording("p.b", "p.a", 0)
x = trial("known_bugs/1588_field_repoint_in_arm", 8, 41, "distinct remaining loan")
x.wording("for h.r", "for h.q", 0)
trial("iter_mut_holder_1399", 6, 591, "slot").wording("*e5", "*e7", 0)
trial("crfix2_slice_from_end", 5, 32, "deref").wording("dereferencing", "formatting", 0)
trial("field_lenders_1354", 8, 186, "deref")
trial("edition2024/rv3_1969_00016", 19, 384, "parameter").wording("a in longest", "b in longest", 0)
trial("param_ref_binding_own", 12, 52, "parameter").wording("argument 1", "argument 2", 0)
trial("return_shared_ref", 6, 113, "parameter").wording("for formatting", "for output", 0)

# The generic caption and "for c.r" are not enough when the two
# destination proofs both identify c.r. There is no unique assignment.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "copied_ref_field_end_1568.rs.z")
b = Body(d, d.bodies[11], list(pointer_targets(d)))
assert [role(b, j, b.by_target[108])[0] for j in (32, 33)] == [" for c.r", " for c.r"]
run(b)
assert not b.reasons[32] and not b.reasons[33]
summary()
