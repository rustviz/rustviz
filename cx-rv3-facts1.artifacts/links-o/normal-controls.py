"""Distinguish a function's ordinary lexical end from every return."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_o_normal import ordinary, run, separate


def check(program, owner, index, shape, remove):
    reason = ("storage after drop at unique normal close" if shape == "scope" else
              "normal close separate from early returns, " + shape)
    x = Trial(run, program, owner, index, expect=reason)
    b = x.b
    ids, hits, _ = x.claim
    i = ids[0]
    if shape == "scope":
        end = b.events[i]
        x.reject([(b.site(i), "ends_slot", 0)], "wrong storage")
        i = only(j for j in b.kind["DropSite"] if b.events[j]["normal"] == end["at"]
                 and b.events[j]["place"] == end["place"])
    site = b.events[i]
    l = site["place"]["local"]
    x.change(i, "replace", True)
    x.change(i, "normal", [site["normal"][0], 1])
    for key in ("glue", "drop_live", "tracked"):
        x.change(i, key, False)
    x.reject([(x.raw["vars"][l], "needs_drop", False)], "no glue")
    x.reject([(x.raw["vars"][l], "user", False)], "unnamed")
    via = ordinary(b, i)
    assert via
    earlier = via[0]
    x.change(earlier, "replace", True)
    x.reject([(b.site(earlier), "span", [0, 1])], "different lexical end")
    x.reject([(x.d.hir, remove, [])], "missing return witness")
    t = hits[0][0]
    m = x.d.marks[t]
    k = m.binding
    x.detach(0)
    x.reject([(x.d.hir, "definition", [h for h in x.d.hir["definition"] if h[:2] != (k.start, k.stop)])],
             "no definition")
    x.reject([(x.d.marks, t, replace(m, role="call"))], "role")
    x.reject([(x.d.marks, t, replace(m, end=m.end + 1))], "extent")
    if shape == "scope":
        x.wording("scope", "loop", 0)
        return x
    x.wording("drop", "keep", 0)
    if shape == "empty":
        x.change(i, "absent", [])
        x.change(i, "drop_origins", [site["at"]])
        return x
    x.change(i, "initialized", [])
    d = only(r for r in x.raw["runtime"] if r["runtime"] == b.events[ids[1]]["runtime"])
    graph = {r["bb"]: r for r in x.raw["runtime_graph"]}
    block = graph[d["runtime"][0]]
    x.reject([(block, "op", "call")], "no runtime destructor")
    x.reject([(block, "at", [0, 0])], "different static owner")
    x.reject([(d, "glue", False)], "no runtime glue")
    x.reject([(d, "type", "Other")], "other type")
    if guard := d["guard"]:
        x.change(i, "absent", [])
        x.reject([(d, "guard", None)], "flag missing")
        x.reject([(guard, "flag", l)], "not a generated flag")
        x.reject([(guard, "on", guard["off"])], "flag orientation")
        x.reject([(graph[guard["switch"]], "flag", None)], "not a flag test")
        if shape == "payload":
            x.wording("String", "value", 0)
            x.reject([(d["place"], "projection", [dict(downcast=0), dict(field=0)])], "wrong payload")
            node = only(r for r in graph.values() if r["at"] == site["at"] and r["dispatch"] and not r["cleanup"])
            x.reject([(node, "dispatch", None)], "missing variant test")
    else:
        x.change(i, "absent", [site["place"]])
    return x


A = "edition2024/rv3_1969_00108"
B = "edition2024/rv3_1907_shared_row_reservation"
C = "edition2024/progen_1906_1127_01_copied_parameter"
check(A, 9, 267, "whole", "leave")
check(A, 9, 308, "whole", "question")
check(A, 9, 268, "scope", "leave")
check(B, 9, 358, "flag", "question")
check(B, 9, 359, "scope", "question")
check(C, 6, 520, "flag", "leave")
check(C, 6, 482, "payload", "leave")
check(C, 6, 521, "payload", "leave")
check("rv3_1935_27", 4, 72, "empty", "leave")
# The inherited distinct-exit proof for this slot needs its other
# caption. The ordinary-site rule must never stand in for that proof.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "branch_destructure_lenders_1405.rs.z")
b = Body(d, d.bodies[6], list(pointer_targets(d)))
assert ordinary(b, 439) and separate(b, 439)
run(b)
assert not any(b.reasons[n] for n in (439, 440, 512))
summary()
