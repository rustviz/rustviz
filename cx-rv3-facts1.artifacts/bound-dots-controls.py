"""Adverse readings at the join of unfolded HIR definitions, real
borrowck MIR, and pointer-visible marks. Program names select tests only.
"""
from collections import Counter
from copy import deepcopy
from unittest.mock import patch
from observe_case import Body, base, pointer_targets, rb
import sys
import rv3_bound_dots as join
from rv3_inventory import inventory, loc

# A loop item whose only use is swallowed by a macro, a component
# accessed through deref, a resolved use in a different binding's
# column, and an independently destructed owned binding.
cases = [
    ("aggregate_iterator_controls_agg7", 16, 42, 18, "r", 20),
    ("aggregate_iterator_controls_agg7", 16, 92, 18, "r", 21),
    ("assign_branch_reborrow_holder_1482", 3, 68, 21, "r", 21),
    ("borrow_ends_from_facts_review", 4, 66, 23, "x", 23),
    ("borrow_ends_from_facts_review", 4, 79, 23, "x", 24),
    ("box_payload_whole_move_898", 4, 383, 90, "s", 37),
]
root = base / sys.argv[1]
counts = Counter()

def prove(d, owner, event):
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    b.prove()
    return [b.conclusions[i] for i in b.reasons[event]]


for name, owner, event, slot, var, row in cases:
    source = root / (name + ".rs.z")
    positive = rb.Drawing(root, source)
    claims = prove(positive, owner, event)
    assert claims, (name, event)
    index = claims[0][1][0][0]
    mark = positive.marks[index]
    key = mark.binding
    h = mark.handle
    assert (key.body, key.local, key.name, mark.line) == (owner, slot, var, row)
    assert positive.dot_definitions[h, row, ""] == key
    counts["positive"] += 1
    with patch.object(join, "apply", lambda d: None):
        initial = rb.Drawing(root, source)
    assert initial.marks[index].binding is None
    assert not prove(deepcopy(initial), owner, event)
    counts["without reader"] += 1
    raw = initial.bodies[owner]
    observed = list(inventory(raw))[event]["raw"]
    assert observed["place"]["local"] == slot
    site = raw["sites"][loc(observed["at"])]
    start, stop = site["span"]
    print(name, owner, event, mark.id, key, observed["k"], observed["at"], site["span"],
          initial.source[start:stop], initial.source[key.start:key.stop], mark.words, flush=True)

    def challenge(reason, edit):
        d = deepcopy(initial)
        m = d.marks[index]
        v = d.bodies[owner]["vars"][slot]
        alias, = v["names"]
        e, = [e for e in d.panel.iter() if e.get("data-rv-id") == m.id]
        edit(d, m, v, alias, e)
        join.apply(d)
        assert (h, row, "") not in d.dot_definitions, (name, event, reason)
        if reason != "already bound":
            assert m.binding is None, (name, event, reason)
        counts[reason] += 1

    identity = (owner, key.start, key.stop)
    challenge("guard local", lambda d,m,v,a,e: v.update(guard_ref=True))
    challenge("second mirror", lambda d,m,v,a,e: d.equivalent[identity].append(key))
    challenge("another alias", lambda d,m,v,a,e: v["names"].append(a))
    challenge("wrong alias", lambda d,m,v,a,e: a.update(name=var + "x"))
    challenge("same letters, different definition", lambda d,m,v,a,e: a["source"].update(span=[0,1]))
    challenge("expanded alias", lambda d,m,v,a,e: a["source"].update(macros=[[1,"fake"]]))
    challenge("callsite", lambda d,m,v,a,e: a["source"].update(callsite=[0,1]))
    challenge("field alias", lambda d,m,v,a,e: a["place"].update(projection=[{"field":0}]))
    challenge("wrong MIR subject", lambda d,m,v,a,e: a["place"].update(local=slot+1))
    challenge("no HIR definition", lambda d,m,v,a,e: d.hir.update(definition=[]))
    challenge("unlinked handle", lambda d,m,v,a,e: (d.tokens.clear(),d.loop_declarations.clear()))
    challenge("another declaration on row", lambda d,m,v,a,e: d.hir["definition"].append(
        [0, 1, row, row, owner, 0, var]))
    challenge("foreign use on row", lambda d,m,v,a,e: d.hir["use"].append(
        [2, 3, row, row, owner, 0, 1, 1, 1, var]))
    challenge("conflicting chosen", lambda d,m,v,a,e: d.chosen.update({h:key}))
    challenge("already bound", lambda d,m,v,a,e: setattr(m, "binding", key))
    challenge("header", lambda d,m,v,a,e: d.columns.update({h: var + "z"}))
    challenge("missing endpoint", lambda d,m,v,a,e: setattr(m, "endpoints", (None,None)))
    challenge("lane", lambda d,m,v,a,e: setattr(m, "lane", "101.0"))
    challenge("branch tip", lambda d,m,v,a,e: d.tips.update({m.id:"1.0"}))
    challenge("side stroke", lambda d,m,v,a,e: d.stroke_lanes.update({m.id:"3.1"}))
    challenge("axis", lambda d,m,v,a,e: d.axes.update({h:d.axes[h]+3}))
    challenge("baseline", lambda d,m,v,a,e: d.baselines.update({row:d.baselines[row]-2}))
    challenge("symbol", lambda d,m,v,a,e: e.set("data-rv-var", "other"))
    challenge("directed", lambda d,m,v,a,e: e.set("data-rv-to", "other"))
    challenge("local shift", lambda d,m,v,a,e: e.set("transform", "translate(10 0)"))
    challenge("ancestor shift", lambda d,m,v,a,e: d.panel.set("transform", "translate(10 0)"))
    challenge("duplicate", lambda d,m,v,a,e: d.panel.append(deepcopy(e)))
    challenge("coincident", lambda d,m,v,a,e: (d.panel.append(deepcopy(e)),
              d.panel[-1].set("data-rv-id","other")))
    challenge("hidden", lambda d,m,v,a,e: setattr(m, "hit", None))
    challenge("extent", lambda d,m,v,a,e: setattr(m, "end", m.end+1))

    def break_sites(d, mode):
        body = d.bodies[owner]
        for ev in body["events"]:
            if ev["place"]["local"] != slot:
                continue
            pt = ev["at"]
            if mode == "unreal":
                body["blocks"][pt[0]]["real"] = False
            elif mode == "cleanup":
                body["blocks"][pt[0]]["cleanup"] = True
            elif mode == "imaginary":
                ev["imaginary"] = True
            else:
                body["sites"][loc(pt)].update(mode)
    for mode in ("unreal", "cleanup", "imaginary"):
        challenge(mode, lambda d,*_: break_sites(d, mode))
    challenge("detached use or kill", lambda d,*_: break_sites(d, {"span":[0,1]}))
    if observed["k"] in ("ScopeEnd", "RuntimeDrop"):
        challenge("wrong storage", lambda d,*_: break_sites(d, {"ends_slot":slot+1}))
        challenge("expanded kill", lambda d,*_: break_sites(d, {"macros":[[1,"fake"]]}))
        challenge("no closing span", lambda d,*_: (d.hir.update(block=[],cycle=[]),d.legs.clear()))
    else:
        challenge("no resolved operand", lambda d,*_: d.hir.update(use=[]))

print("readings", sum(counts.values()), counts)
