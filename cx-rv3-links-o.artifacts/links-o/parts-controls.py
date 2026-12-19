"""Change the exact complement, runtime chain, heading or selected part."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_departures import routes
from rv3_link_o_parts import fields, omitted, run, writer


def check(path, owner, n, reason, word):
    x = Trial(run, path, owner, n, expect=reason)
    b = x.b
    i, *runs = x.claim[0]
    assert runs and set(runs) == set(b.peers(b.events[i]["at"], "RuntimeDrop"))
    e = b.events[i]
    l = e["place"]["local"]
    target = x.claim[1][0][0]
    m = b.by_target[target].m
    x.detach(0)
    x.wording(word, "other", 0)
    for k, v in (("role", "call"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                 ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{k: v}))], k)
    x.reject([(x.d.hir, "definition", [])], "no declaration")
    x.reject([(b.site(i), "span", [0, 1])], "other witness")
    x.reject([(b.v[l], "needs_drop", False)], "no destructor")
    for key in ("tracked", "glue", "drop_live", "normal", "glue_paths", "initialized"):
        x.change(i, key, [] if isinstance(e[key], list) else False)
    x.change(i, "absent", [*e["absent"], e["place"]])
    x.change(i, "replace", not e["replace"])
    graph = {q["bb"]: q for q in b.raw["runtime_graph"]}
    for j in runs:
        at = b.events[j]["runtime"]
        r = only(op for op in b.raw["runtime"] if op["runtime"] == at)
        g = graph[at[0]]
        x.reject([(g, "op", "goto")], "no Drop terminator")
        x.reject([(g, "targets", [])], "missing normal successor")
        x.reject([(g, "at", [-1, 0])], "wrong static site")
        x.reject([(r, "guard", {"flag": 55})], "guarded")
        x.reject([(r, "glue", False)], "runtime glue")
        x.reject([(r, "place", e["place"])], "whole")
        step, = r["place"]["projection"]
        if "subslice" in step:
            sub = step["subslice"]
            x.reject([(sub, "from", sub["from"] + 1)], "first element")
            x.reject([(sub, "to", sub["to"] + 1)], "exclusive end")
            x.reject([(sub, "from_end", True)], "slice")
            x.reject([(r, "type", "[Other; 1]")], "element type")
            x.reject([(b.v[l], "ty", "[Other; 1]")], "source array")
        else:
            x.reject([(step, "field", 9999)], "field index")
            x.reject([(r, "fields", ["other"])], "runtime name")
            x.reject([(x.d.members[m.binding], (step["field"],), "other")], "HIR name")
    if e["replace"]:
        a = writer(b, i)
        x.change(a, "place", dict(local=0, projection=[]))
        parts = fields(b, i, runs, m)
        name, move = omitted(b, i, parts, m)
        x.change(i, "absent", [])
        x.change(move, "move_out", False)
        x.change(move, "copy_type", True)
        x.change(move, "fields", ["other"])
        x.change(move, "place", b.events[runs[0]]["place"])
        x.wording("was moved out", "is still present", 0)
    dep, = routes(b.d, b.raw).origins(e["at"])
    if dep:
        ret = only(b.peers(dep.write, {"Assignment", "CallResult"}, dict(local=0, projection=[])))
        x.change(ret, "place", e["place"])
    return x


array = "retained array range"
pair = "listed retained fields"
complement = "remaining fields after a move"
check("p4_array_moves", 6, 25, array, "a[1]")
check("scope_drop_review", 10, 15, array, "[1..65]")
check("slice_pattern_arms_1144", 7, 57, array, "three[1..3]")
check("slice_elem_moves_1285", 7, 67, array, "opts[1]").wording("matches None", "matches Some", 0)
check("slice_elem_moves_1285", 7, 61, array, "matches Some")
check("or_pattern_three_places", 3, 60, pair, "t.1 and t.2")
check("scope_drop_review", 29, 25, pair, "p.z and p.a").wording("is true", "is false", 0)
check("known_bugs/1653_or_pattern_unreachable", 8, 103, pair, "takes the early exit")
check("known_bugs/1636_self_struct_update", 9, 12, complement, "p.b")
check("reassign_partly_moved", 6, 133, complement, "w.0")
check("struct_reassign_from_self_1508", 12, 19, complement, "q.a").wording("is true", "is false", 0)
check("struct_reassign_from_self_1508", 12, 120, complement, "else branch")

# The dot at the closing brace is a whole-value drop for the other edge.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "block_break_local_1288.rs.z")
b = Body(d, d.bodies[7], list(pointer_targets(d)))
run(b)
assert not b.reasons[13]
summary()
