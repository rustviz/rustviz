"""Prove the relation to one returned product and both hidden stores."""
from observe_case import Trial, only, replace, summary
from rv3_link_destructure import landing
from rv3_link_payloads import returned
from rv3_link_unpacked_calls import unpacked_calls


def trial(f, owner, index, first, *others, head=None, temporary=False):
    t = Trial(unpacked_calls, f, owner, index)
    b = t.b
    goals = [landing(b, i) for i in (first, *others)]
    c = returned(b, goals[0].read)
    j = c.result
    steps = [n for g in goals for n in g.steps]
    assert set(t.claim[0]) == set(steps if temporary else [j, *steps])
    for h in ("application", "initializer", "operation", "definition", "use"):
        t.reject([(t.d.hir, h, [])], "missing " + h)
        t.reject([(t.d.hir, h, t.d.hir[h]*2)], "duplicate " + h)
    t.change(j, "callee", "other")
    t.change(j, "successor", [0, 0])
    t.change(j, "type", "Wrong")
    t.change(j, "place", dict(local=0, projection=[]))
    seen = set()
    for slot, (anchor, *_) in enumerate(t.claim[1]):
        if anchor in seen:
            continue
        seen.add(anchor)
        t.detach(slot)
        marks = t.d.marks
        m = marks[anchor]
        t.reject([(marks, anchor, replace(m, role="call"))], "role")
        t.reject([(marks, anchor, replace(m, symbols=("other", "")))], "symbols")
        if m.lane:
            t.reject([(marks, anchor, replace(m, lane=""))], "missing lane")
        if head:
            t.wording(head, "opposite", slot)
        t.wording(c.target(), "other_function", slot)
        if not m.column.startswith("(temporary"):
            token = b.by_target[anchor].m.binding
            t.reject([(t.d.tokens, m.handle, t.d.tokens[m.handle] - {(token.start, token.stop)})],
                     "declaration token")
        else:
            t.wording("whole temporary", "other temporary", slot)
            t.wording("moved out", "copied", slot)
    for g in goals:
        for q in g.steps:
            e = b.events[q]
            t.change(q, "op", "Cast")
            t.change(q, "type", "Other")
            t.change(q, "repr", dict(e["repr"], glue=not e["repr"]["glue"]))
            if q != g.read:
                t.change(q, "place", dict(e["place"], projection=[dict(field=0)]))
            if e["k"] == "Move":
                t.change(q, "copy_type", True)
                t.change(q, "move_out", [])
                t.change(q, "ordinal", 1)
        r = b.events[g.read]
        t.change(g.read, "fields", ["other"])
        for pos, step in enumerate(r["place"]["projection"]):
            proj = list(r["place"]["projection"])
            proj[pos] = dict(field=1-step["field"])
            t.change(g.read, "place", dict(r["place"], projection=proj))
        if len(r["fields"]) > 1:
            t.reject([(t.d.hir, "field", [])], "missing intermediate field")
            t.reject([(t.d.hir, "field", t.d.hir["field"]*2)], "duplicate intermediate field")
        if not r["fields"][0].isdecimal():
            raw = only(u for u in t.d.bodies.values() if u["name"] == c.block["callee"])
            q = only(q for q in raw["events"] if q.get("aggregate")
                     and q["place"] == dict(local=0, projection=[]))
            fields = q["aggregate"]["fields"]
            t.reject([(q["aggregate"], "fields", fields[::-1])], "callee field order")
            t.reject([(q["aggregate"], "destructor", True)], "destructor")
            arg = only(e for e in raw["events"] if e["at"] == q["at"]
                       and e.get("ordinal") == r["place"]["projection"][0]["field"])
            t.reject([(arg, "type", "Other")], "callee field type")
        v = b.events[g.final]["place"]["local"]
        m = only(t.d.marks[x] for x in seen if b.by_target[x].m.binding.local == v)
        use = tuple(b.site(g.final)["span"])
        t.reject([(t.d.tokens, m.handle, t.d.tokens[m.handle] - {use})], "destination use")
        t.wording(" to " + m.column + ".", " to other.")


left = "destructure_assign_temporary_leftover"
trial(left, 8, 4, 3, temporary=True)
trial(left, 8, 24, 18, temporary=True)
trial(left, 8, 32, 33, 35)
trial(left, 8, 48, 33, 35)
trial("tuple_destructure_assign", 4, 61, 62)
trial("combos/fsm_destr_assign_drops_old_state", 19, 17, 9, 11)
trial("combos/fsm_destr_assign_drops_old_state", 19, 24, 9, 11)
trial("geometry_1907/rv3_1907_2711_31_arrow_along_leg", 10, 39, 31, 33)
trial("head_boxed_in_comes_in_level_1499", 15, 38, 35, 37, head="is false")
trial("edition2024/rv3_1969_00283", 15, 289, 271, 273, head="flag is true")
summary()
