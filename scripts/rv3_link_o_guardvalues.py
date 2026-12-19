"""The guard borrows the value a binding will receive on success.

The compiler supplies two different locals at the same pattern token.
Pair the GuardView's Ref with the real transfer of the very same
projection. Check the match input, any variant edge and the guard
restriction on the successful binding's column.
"""
from rv3_borrows import erased
from rv3_calls import call
from rv3_link_guard_slots import anonymous, view_pair
from rv3_link_guards import origin
from rv3_link_o_projections import binding
from rv3_link_patterns import path_to
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import outcomes
from rv3_transfers import payload, tuple_fields


def scrutinee(b, i, arm):
    q = b.events[i]
    l = q["place"]["local"]
    w = only(b.defs[l])
    if w is None or not b.scratch(l):
        return
    e = b.events[w]
    site = b.site(w)
    lo, hi = site["span"]
    if (e["place"]["projection"] or e["fields"] or erased(e["type"]) != b.v[l]["ty"]
            or b.v[l]["source"] != site or site["macros"] or site["span"] != site["callsite"]
            or not arm[4] < lo < hi < arm[8] or b.d.source[arm[4]:lo].strip() != b"match"
            or b.d.source[hi:arm[8]].strip() != b"{"):
        return
    if e["k"] == "CallResult":
        c = call(b, w)
        if (c and c.result == w and c.written and c.written[:2] == (lo, hi)
                and c.block.get("call_source") == "Normal" and e["callee"] == c.block["callee"]
                and e["successor"] and not e["unit"]):
            return w
    elif e["k"] == "Assignment" and e["op"] == "Aggregate" and e["aggregate"] and e["successor"] is None:
        return w


def projected(b, v, pair, arm):
    i, _, g, name, put, _ = pair
    w = scrutinee(b, i, arm)
    if w is None:
        return
    q = b.events[i]
    p = q["place"]
    actual = b.v[p["local"]]["ty"]
    result = b.v[b.events[put]["place"]["local"]]["ty"]
    pattern = b.d.source[g[7]:g[8]].decode()
    shape = b.events[w].get("aggregate")
    cases = outcomes(b, q["at"][0])
    if not b.reaches(w, i) or not path_to(b, w, i, only(cases)):
        return
    if cases:
        proof = origin(b, v)
        part = payload(b, i)
        if (not proof or proof[:4] != pair[:4] or not part or part[0] != only(cases)
                or part[1] or part[3] or part[4] or part[2]["arity"] != 1
                or proof[5] != part[2]["name"] or q["fields"] != ["0"]
                or pattern != f"{proof[5]}({name})"):
            return
        if proof[5] == "Some":
            if actual != f"std::option::Option<{result}>":
                return
        elif proof[5] != "Ok" or not actual.startswith(f"std::result::Result<{result}, "):
            return
        if shape and (shape["kind"] != "enum" or shape["arity"] != 1 or shape["fields"] != ["0"]
                      or shape["name"] != proof[5] or shape["variant"] != part[2]["index"]):
            return
        return [w, *proof[6]]
    if (not q["fields"] or len(p["projection"]) != len(q["fields"])
            or shape and (shape["kind"] != "tuple" or shape["arity"] != 2)):
        return
    # Follow each tuple index in the compiler type and the HIR pattern.
    # Restrict this syntax to actual pairs with single binding leaves.
    for step, label in zip(p["projection"], q["fields"], strict=True):
        fields, slots = tuple_fields(actual), tuple_fields(pattern)
        if not fields or not slots or label not in ("0", "1") or step != {"field": int(label)}:
            return
        actual, pattern = fields[int(label)], slots[int(label)]
    if actual == result and pattern == name:
        return [w]


def established(b, pair):
    i, a, g, name, put, read = pair
    q, ref, store, value = (b.events[j] for j in (i, a, put, read))
    l = store["place"]["local"]
    v = b.v[l]
    site = b.site(i)
    pos = b.body, *site["span"]
    debug = only(d for d in v.get("names", ()) if d["place"] == store["place"] and d["name"] == name)
    keys = b.d.equivalent.get(pos, ())
    view = b.d.by_definition.get(pos)
    if (not view or view.local != q["store"]["local"] or view.name != name
            or len(keys) != 2 or {k.local for k in keys} != {l, view.local}
            or not v["user"] or not debug or debug["source"] != site or v["source"] != site or b.site(read) != site
            or only(b.defs[l]) != put or ref["auto_ref"] or ref["fields"] or ref["successor"] is not None
            or store["op"] != "Use" or store["fields"] or store["successor"] is not None
            or value["op"] != "Use" or value["ordinal"] != 0 or value["at"] != store["at"]
            or value["repr"] != store["repr"] or value["k"] not in ("Move", "Copy")):
        return
    leg = only(h for h in b.d.hir["leg"] if h[4:7] == g[4:7])
    arm = b.d.legs.get((b.owner, f"{g[5]}.{g[6]}"))
    if (leg and arm and not g[6] and leg[:4] + leg[7:] == arm
            and only(h for h in b.d.hir["match"] if h == arm[4:8])
            and only(h for h in b.d.hir["arm"] if h == arm[:4])):
        return arm


def witness(b, v, pair, t):
    i, _, _, name, put, _ = pair
    l = b.events[put]["place"]["local"]
    m = t.m
    key = m.binding
    tok = binding(b, key, l, guard=True)
    if (not tok or tok[5] != "value" or key not in b.d.equivalent[b.body, key.start, key.stop]
            or m.column != name or b.binding(m, m.handle) != key or m.symbols[1]
            or not dot(b, i, m) or m.lane or b.d.stroke_lanes.get(m.id)
            or not b.d.on_branch(m)):
        return
    # On a shared dot a generic statement about the successful move
    # can make the guard look as if it were conditional on success.
    if any(head == "On this path, " for seq in t.words for head, _ in seq):
        return
    return anonymous(b, v, t, i, name, put)


def run(b):
    for v in b.kind["GuardView"]:
        pair = view_pair(b, v)
        if not pair:
            continue
        i, a, _, _, put, read = pair
        if b.rows[i]["rule"] or b.reasons[i] or not (arm := established(b, pair)):
            continue
        if not (steps := projected(b, v, pair, arm)):
            continue
        hit = only(h for t in b.participants[b.events[put]["place"]["local"]]
                   if (h := witness(b, v, pair, t)))
        if hit:
            b.record([i], [hit], "guard borrows the matched value before the binding receives it",
                     via=[v, a, put, read, *steps])
