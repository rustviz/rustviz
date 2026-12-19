"""Independently vary the exit cut, initialized state and runtime test."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_departures import routes
from rv3_link_o_returnflags import departure, run, states


def check(path, owner, index, size=1):
    x = Trial(run, path, owner, index, expect="drop flag resolved for each return")
    b = x.b
    (i, n), hits, _ = x.claim
    assert len(hits) == size
    e = b.events[i]
    rt = routes(b.d, b.raw)
    flags = states(b, i, rt)
    assert flags and len(hits) == sum(v != "empty" for v in flags.values())
    for j, (target, *_refs) in enumerate(hits):
        x.detach(j)
        x.wording("drop", "keep", j)
        m = x.d.marks[target]
        for attr, new in (("role", "call"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1])):
            x.reject([(x.d.marks, target, replace(m, **{attr: new}))], attr)
        if m.lane:
            x.reject([(x.d.marks, target, replace(m, lane=""))], "missing lane")
        key = m.binding
        x.reject([(x.d.hir, "definition", [h for h in x.d.hir["definition"] if h[:2] != (key.start, key.stop)])],
                 "wrong definition")
    for prop in ("glue", "tracked", "drop_live"):
        x.change(i, prop, False)
    for prop in ("initialized", "absent", "glue_paths", "arrivals"):
        x.change(i, prop, [])
    x.change(i, "replace", True)
    x.change(i, "normal", [e["normal"][0], 1])
    x.reject([(b.v[e["place"]["local"]], "needs_drop", False)], "no glue")
    x.change(i, "arrivals", e["arrivals"] + e["arrivals"][:1])
    for dep, status in flags.items():
        writer, *proof = departure(b, dep)[0]
        x.change(writer, "place", e["place"])
        x.reject([(x.d.hir, "question" if dep.residual else "leave", [])], "no HIR exit")
        cut = next(a for a in e["arrivals"] if a["via"][0] == dep.write[0])
        x.change(i, "arrivals", [a for a in e["arrivals"] if a != cut])
        x.reject([(cut, "whole", not cut["whole"])], "not whole")
        if status != "mixed":
            x.reject([(cut, "absent", not cut["absent"]), (cut, "root", cut["absent"]),
                      (cut, "whole", cut["absent"]), (cut, "any", cut["absent"])], "swapped histories")
        x.change(proof[0], "op", "Call")
        x.change(proof[0], "ordinal", 1)
        x.change(proof[0], "copy_type", False)
        if dep.residual:
            x.reject([(b.blocks[dep.write[0]], "lang", "Other")], "not FromResidual")
            x.reject([(b.blocks[b.events[proof[-1]]["at"][0]], "lang", "Other")], "not TryBranch")
    d = only(v for v in x.raw["runtime"] if v["runtime"] == b.events[n]["runtime"])
    graph = {a["bb"]: a for a in x.raw["runtime_graph"]}
    guard = d["guard"]
    x.reject([(d, "glue", False)], "no runtime glue")
    x.reject([(d, "place", dict(local=0, projection=[]))], "other slot")
    x.reject([(d, "guard", None)], "no guard")
    x.reject([(d, "type", "Other")], "other type")
    x.reject([(guard, "on", guard["off"])], "flag polarity")
    x.reject([(guard, "flag", e["place"]["local"])], "slot is not a flag")
    x.reject([(graph[guard["switch"]], "flag", None)], "no matching runtime switch")
    x.reject([(graph[guard["on"]], "op", "call")], "wrong runtime operation")
    x.reject([(graph[guard["on"]], "targets", [])], "missing convergence")
    return x


check("return_if_value", 3, 10).wording("b is true", "b is false", 0)
check("stop_bar_under_dot_1375", 4, 14).wording("c is true", "c is false", 0)
check("vfix6_exit_drop_after_short_circuit", 13, 15, 2).wording("a is false", "a is true", 0)
check("scope_drop_edges", 8, 38).wording("0 arm", "1 arm", 0)
check("call_arg_before_try_1195", 10, 105).wording("one ? succeeds and the next fails", "? succeeds", 0)
check("edition2024/cn2w2_producers_batch_b", 22, 58).wording("? takes the early exit", "? succeeds", 0)
check("known_bugs/1660_try_after_diverging_assignment", 3, 55, 2).wording("o? fails", "o? succeeds", 1)
check("rv3_issues/1784_try_before_loop_assign", 3, 59, 2).wording("i > n", "i < n", 1)

# A bare question mark on a row with two different early returns.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "try_two_operands_on_a_line.rs.z")
b = Body(d, d.bodies[3], list(pointer_targets(d)))
run(b)
assert not b.reasons[60] and not b.reasons[73]
summary()
