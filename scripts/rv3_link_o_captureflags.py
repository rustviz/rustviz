"""Destruction of an owned closure member consumed on only one edge.

The captured Boolean controls the explicit call in the closure. The
compiler's separate drop flag controls the retained call on exit.
Require both checks and the state of the member on *both* routes.
"""
from rv3_boundaries import edges
from rv3_closure_moves import fields
from rv3_link_capture_arms import readings
from rv3_link_captured import construction
from rv3_link_o_captureremnants import consumed, creator, exact, exit_drop
from rv3_link_o_innerloans import slot
from rv3_observe import LEND, READS, only
from rv3_paths import direct_outcome, outcomes
from rv3_transfers import noncopy, using


def routes(b, i, k, sent):
    case = only(outcomes(b, b.events[k]["at"][0]))
    if not case or case[:3] != ("bool", True, 0):
        return
    head = b.blocks[0]
    yes = case[3]
    no = only(t for t, j in head["targets"] if not j and t != yes)
    if (no is None or direct_outcome(b, 0, no) != ("bool", False, 0, no, None)
            or direct_outcome(b, 0, yes) != case or not head["tested"]):
        return
    decision = only(b.peers(head["end"], READS, head["tested"]))
    w = only(b.defs[head["tested"]["local"]])
    u = using(b, w) if w is not None else None
    if (decision is None or u is None or b.events[decision]["op"] != "SwitchInt"
            or b.definition(decision) != w or b.events[u]["k"] != "Copy" or not b.events[u]["copy_type"]
            or b.events[u]["type"] != "bool" or b.events[u]["place"]["local"] != 1):
        return
    result = b.events[sent[-1]]
    join = b.events[i]["at"][0]
    back = result["successor"][0]
    if (result["at"] != b.blocks[yes]["end"] or result["callee"] != "std::mem::drop"
            or result["successor"] != [back, 0] or len({0, yes, no, back, join}) != 5
            or edges(b, result["at"]) != [(back, 0)]
            or b.pred.get((join, 0)) != {tuple(b.blocks[d]["end"]) for d in (no, back)}):
        return
    for d in (0, yes, no, back):
        bb = b.blocks[d]
        if (not bb["checked"] or not bb["real"] or bb["cleanup"] or bb["checked_targets"] != bb["targets"]
                or d in (no, back) and edges(b, bb["end"]) != [(join, 0)]):
            return
    states = {(back, join): False, (yes, back, join): False, (0, yes, back, join): False,
              (no, join): True, (0, no, join): True}
    e = b.events[i]
    for arrival in e["arrivals"]:
        intact = states.pop(tuple(arrival["via"]), None)
        part = only(arrival["parts"])
        if (intact is None or not part or part["place"] != b.events[k]["place"]
                or part["init"] != intact or part["absent"] == intact or arrival["whole"] != intact
                or not arrival["root"] or not arrival["any"] or arrival["absent"]):
            return
    if not states:
        return [u, w, decision]


def survivor(b, built, i, n):
    a, _, ops = built
    e, r = b.events[i], b.events[n]
    g = r["guard"]
    if (not g or r["fields"] != [None] or r["type"] != "std::string::String" or len(ops) != 2
            or e["initialized"] != [e["place"], r["place"]] or e["absent"] != [r["place"]]):
        return
    graph = {d["bb"]: d for d in b.raw["runtime_graph"]}
    node = graph[g["on"]]
    if (g["off"] not in graph or graph[g["off"]]["cleanup"]
            or only(t for t in node["targets"] if not graph[t]["cleanup"]) != g["off"]):
        return
    uses = [j for j in b.users[1] if b.events[j]["k"] in LEND | READS]
    k = only(j for j in uses if b.events[j]["k"] == "Move")
    if k is None or not (data := slot(b, built, k)):
        return
    f, member = data
    if (member or f.by_ref or f.place != r["place"] or f.ty != r["type"]
            or b.v[1].get("drop_fields") != [a.events[f.operand]["ordinal"]]
            or not noncopy(a.events[f.operand]) or not (sent := consumed(b, f, k))):
        return
    path = routes(b, i, k, sent)
    if not path or sorted(uses) != sorted([k, path[0]]) or not (test := slot(b, built, path[0])):
        return
    flag, part = test
    if (part or flag.by_ref or flag.binding == f.binding or flag.ty != "bool"
            or a.events[flag.operand]["k"] != "Copy" or not a.events[flag.operand]["copy_type"]):
        return
    field = only(s for s in fields(b) if s.binding == f.binding and s.place == f.place and s.ty == f.ty)
    if field:
        return f, field, flag, sent, path


def receipts(b, i, n, f, field, flag, sent):
    name = f.binding.name
    inside = "Inside the closure, "
    cue = f"{inside}when the captured {flag.binding.name} is true, "
    move = (cue, f"move from the captured {name} to drop.")
    explain = [("", f"{name}’s resource has moved."), ("", f"You can’t use {name}."), move,
               (inside, f"Rust checks a drop flag before dropping the captured {name}."),
               ("", "This String value isn’t Copy.")]
    brief = [("", f"{name} moved."), ("", "Unusable."), move,
             (inside, f"the captured {name} dropped only if its flag is set."), ("", f"{name} has a non-Copy type.")]
    for t in f.parent.participants[f.binding.local]:
        if not exact(b, f, t, [i, n, *sent], name) or t.words != [explain, brief]:
            continue
        # The third sentence is a premise, with its own qualified arm.
        match = only(readings(b, field, t))
        if (match and match[0] == (sent[1], sent[0], sent[2]) and match[2] == (sent[3],)
                and match[1][1:] == ([2, 1], [2, 1])):
            yield t.target, [3, 1], [3, 1]


def run(b):
    if b.raw["kind"] != "Closure" or b.v[1]["ref"] or not b.kind["DropSite"]:
        return
    built = construction(b)
    if not built or not (h := creator(b, built)):
        return
    for i in b.kind["DropSite"]:
        n = exit_drop(b, i, h)
        if n is None or not (result := survivor(b, built, i, n)):
            continue
        f, field, flag, sent, path = result
        hit = only(receipts(b, i, n, f, field, flag, sent))
        if hit:
            b.record([i, n], [hit], "flagged destruction of the remaining capture", capture=f.binding,
                     via=[*path, *sent])
