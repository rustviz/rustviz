"""A successful value, the overflow flag, and the destination have distinct jobs."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_index import subscript
from rv3_link_updates import update, updates


def check(f, o, i, part):
    x = Trial(updates, f, o, i)
    b = x.b
    op, ids, read = update(b, i)
    _, refs, _ = x.claim
    x.detach(0)
    k = refs[0][0]
    m = x.d.marks[k]
    x.wording(part, "other_place", 0)
    for attr, val in (("end", 9999), ("role", "fn"), ("endpoints", (None, None))):
        x.reject([(x.d.marks, k, replace(m, **{attr: val}))], attr)
    if m.lane:
        x.reject([(x.d.marks, k, replace(m, lane=""))], "erased lane")
    for h in ("use", "operation"):
        x.reject([(x.d.hir, h, [])], "missing " + h)
    j = ids[1]
    slot = b.events[j]["place"]["local"]
    a = only(b.defs[slot])
    block = b.blocks[b.events[a]["at"][0]]
    flag = only(b.peers(block["end"], "Move", dict(local=slot, projection=[dict(field=1)])))
    x.reject([(block, "checked_targets", [])], "missing normal successor")
    x.reject([(block["overflow"], "normal", [0, 0])], "wrong overflow target")
    x.change(a, "operator", "Div")
    x.change(a, "type", "(bool, i32)")
    x.change(read, "ordinal", 3)
    x.change(read, "place", dict(local=0, projection=[]))
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "successor", [0, 0])
    for n, field in ((flag, 0), (j, 1)):
        x.change(n, "move_out", [])
        x.change(n, "copy_type", False)
        x.change(n, "place", dict(local=slot, projection=[dict(field=field)]))
    if len(ids) == 3:
        # The inventory derives ReferentWrite from the store and its base.
        v = b.v[b.events[i]["place"]["local"]]
        x.reject([(v, "immutable_ref", True)], "immutable base")
    if len(refs) == 2:
        q = subscript(b, x.claim[0][0])
        x.change(q.result, "callee", "std::ops::Index::index")
        x.change(q.result, "arity", 1)
        x.change(q.stage, "auto_ref", False)
        x.change(q.moved, "move_out", [])
        x.change(q.loan, "kind", "Shared")
        x.wording(q.text, "other[9]", 0)
    return x


check("box_deref_assign", 3, 5, "*b")
check("box_deref_reborrow_holders", 11, 13, "q.1")
check("known_bugs/1689_kept_field_loans", 78, 13, "inner.0")
check("rv3_facts_review_1833", 14, 26, "h.r")
check("cursor_as_mut_main_2023", 6, 42, "n.val").wording("On each pass", "After the loop", 0)
check("field_through_box_2025", 10, 6, "mutable reference")
check("shapes/v13_s20_split_at_mut", 3, 55, "indexed element of *left")
check("shapes/v13b_f03_option_mut_juggle", 3, 32, "**r").wording("Some arm", "None arm", 0)
check("shapes/v13b_f03_option_mut_juggle", 3, 90, "mutable reference r")
x = check("p4_arm_review", 8, 78, "mutable reference r")
use = list(x.d.hir["use"])
def at(i):
    op = update(x.b, i)[0]
    return only(u for u in use if u[4] == x.b.owner and op[6] <= u[0] < u[1] <= op[7])
a, other = at(78), at(70)
assert a[-1] == other[-1] and a[5:7] != other[5:7]
use[use.index(a)] = (*a[:5], *other[5:7], *a[7:])
x.reject([(x.d.hir, "use", use)], "other arm's binding")
check("index_assign", 5, 31, "element of v")
check("compound_assign", 6, 18, "element of *v")
check("combos/two_phase_compound_assign_index_in_loop", 3, 74, "element of *nums")
check("element_write_in_arm", 3, 29, "element of v").wording("When c is true", "When c is false", 0)
summary()
