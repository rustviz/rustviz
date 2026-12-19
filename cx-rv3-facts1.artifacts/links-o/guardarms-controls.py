"""Remove either cut of the guard or damage its route to the next arm."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_guards import guard_views
from rv3_link_o_guardarms import cuts, run, view_of


def joint(b):
    guard_views(b)
    run(b)


class ArmTrial(Trial):
    """A changed assignment may remove a synthetic GuardView.

    Track the challenged LoanEnd through any resulting index shift.
    """
    def read(self):
        b = super().read()
        if hasattr(self, "edge"):
            index = only(h for h, e in enumerate(b.events) if e["k"] == "LoanEnd"
                         if (b.events[h]["loan"], b.events[h]["at"]) == self.edge)
            assert index is not None, self.edge
            self.index = index
        else:
            e = b.events[self.index]
            self.edge = e["loan"], e["at"]
        return b


def check(program, owner, n, count, token):
    x = ArmTrial(joint, program, owner, n, expect="guard reference on success and resuming match")
    b = x.b
    e = b.events[n]
    i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
    q = b.events[i]
    v = only(b.peers(q["at"], "GuardView", q["store"]))
    _, a, g, name, prefix, case, extra = view_of(b, v)
    j, failure, yes, no, (read, made, ref) = cuts(b, i, g)
    assert failure == n and len(x.claim[0]) == count
    for cite in (0, 2):
        x.detach(cite)
        target = x.claim[1][cite][0]
        m = b.by_target[target].m
        x.reject([(x.d.stroke_lanes, m.id, "wrong")], "other stroke")
        x.wording(token, "unknown", cite)
        x.wording(" ends", " continues", cite)
        for key, value in (("end", m.end + 1), ("endpoints", m.endpoints[::-1]), ("role", "call"),
                           ("words", [s + " " + s for s in m.words])):
            x.reject([(x.d.marks, target, replace(m, **{key: value}))], key)
        h = b.owner, m.lane.split("/")[-1]
        x.reject([(x.d.legs, h, (*x.d.legs[h][:-1], "else"))], "wrong arm")
    x.wording("guard", "arm", 0)
    x.wording("false", "true", 2)
    for key in ("binding", "definition", "guard"):
        x.reject([(x.d.hir, key, [])], key)
    x.reject([(b.v[q["store"]["local"]], "guard_ref", False)], "ordinary binding")
    x.reject([(b.v[q["store"]["local"]], "immutable_ref", False)], "mutable view")
    x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "other loan")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "no live path")
    x.change(i, "region", 999999)
    x.change(i, "place", q["store"])
    x.change(i, "store", q["place"])
    x.change(i, "fields", ["other"])
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(a, "op", "Use")
    x.change(a, "type", "&other")
    x.change(ref, "successor", [0, 0])
    x.change(read, "copy_type", False)
    x.change(read, "ordinal", 2)
    x.change(made, "type", "i32")
    for h in (ref, j, n):
        x.change(h, "imaginary", True)
    for h in (j, n):
        x.change(h, "place", q["store"])
        x.change(h, "successor", [0, 0])
        x.reject([(b.raw, "region_exits", [c for c in b.raw["region_exits"]
                                          if c != [b.events[h]["successor"], e["loan"]]])], "other exit")
    x.reject([(b.blocks[no[3]], "targets", [[yes[3], 0]])], "other resumption")
    if prefix == "array":
        x.reject([(b.v[q["place"]["local"]], "ty", "[other; 2]")], "other element")
    elif prefix is None and len(q["fields"]) == 2:
        x.reject([(b.v[q["place"]["local"]], "ty", "(i32, i32)")], "other tuple")
    if case:
        x.change(extra[1], "input", None)


check("crfix2_guard_payload_len", 3, 28, 1, "String in o")
check("match_guard_reads_binding", 3, 38, 1, "matching Some")
check("known_bugs/1595_struct_arm_parts_moved", 26, 9, 1, "y.a")
check("partial_move_one_arm_tuple", 3, 25, 1, "t.0")
check("partial_move_one_arm_tuple", 3, 26, 3, "t.1.0")
check("match_tuple_literal_moves", 3, 122, 3, "t.1.1")
check("slice_elem_moves_1285", 6, 34, 3, "arr[0]")
check("slice_patterns_all_elems_1302", 8, 29, 3, "am[0]")
check("combos/guard_with_slice_pattern_array_move", 3, 32, 3, "arr[0]")
check("combos/guard_with_rest_pat_partial_move", 7, 14, 1, "job.priority")

folder = base / sys.argv[1]
for p, k, n in (("partial_move_one_arm_struct", 7, 15), ("shadow_match_arm", 3, 42),
                ("combos/guard_with_slice_pattern_array_move", 3, 33)):
    d = rb.Drawing(folder, folder / (p + ".rs.z"))
    b = Body(d, d.bodies[k], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[n]
summary()
