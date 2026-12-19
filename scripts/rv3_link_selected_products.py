"""Whole products chosen before a let pattern splits them.

The student sees one loss per whole product and a separate conditional
receipt at each binding. Check these together, including a possible tuple
literal on the other path. No partial reconstruction of missing positions.
"""
from collections import defaultdict

from rv3_borrows import erased
from rv3_contact import anchors, field_at, resolved_use
from rv3_destruction import ord_name
from rv3_link_arm_fields import distinct, route, source_dot
from rv3_link_branch_products import record
from rv3_link_destructure import alternatives, deliveries, packet
from rv3_link_joins import named
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_observe import only, quote
from rv3_paths import outcomes
from rv3_receipts import binding_end
from rv3_transfers import noncopy, using


def condition(b, split, legs):
    """Direct match on a bool or the one Copy feeding an if."""
    block = b.blocks[split]
    p = block["tested"]
    if not p or p["projection"] or b.v[p["local"]]["ty"] != "bool":
        return
    a, z = legs[0][7:9]
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and a < h[0] < h[1] <= legs[0][0])
    if not use or use[0] >= use[1] or b.d.source[slice(*use[:2])].decode() != use[-1]:
        return
    if [h[-1] for h in legs] == ["if", "else"]:
        if any(h[11:13] != use[:2] for h in legs):
            return
        w = only(b.defs[p["local"]])
        j = using(b, w) if w is not None else None
        if j is None or not b.scratch(p["local"]):
            return
        e = b.events[j]
        if (e["at"][0] != split or b.events[w]["place"] != p or b.events[w]["type"] != "bool"
                or e["k"] != "Copy" or not e["copy_type"] or e["type"] != "bool"
                or b.site(j)["macros"] or tuple(b.site(j)["span"]) != use[:2]):
            return
        p = e["place"]
    elif (any(h[-1] != "match" for h in legs) or (a, z, *legs[0][9:11]) not in b.d.hir["match"]
          or [b.d.source[slice(*h[11:13])] for h in legs] != [b"true", b"false"]):
        return
    if p["projection"] or not resolved_use(b, p["local"], list(use[:2]), True):
        return
    key = b.d.by_definition.get((b.body, *use[5:7]))
    if (key and key.local == p["local"] and key.name == use[-1]
            and only(h for h, k in b.d.chosen.items() if k == key and b.d.columns[h] == key.name
                     and {use[:2], use[5:7]} <= b.d.tokens[h])):
        return key.name


def paths(b, starts, init):
    legs = sorted((h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == init[:2]),
                  key=lambda h: h[6])
    if len(legs) != 2 or [h[6] for h in legs] != [0, 1] or legs[0][5] != legs[1][5]:
        return
    by_leg = {}
    for i in starts:
        s = b.site(i)
        a, z = s["span"]
        h = only(q for q in legs if q[0] <= a < z <= q[1])
        case = only(outcomes(b, b.events[i]["at"][0]))
        if (not h or s["macros"] or s["callsite"] != [a, z] or not case
                or case[:2] != ("bool", h[6] == 0) or h[6] in by_leg):
            return
        by_leg[h[6]] = i, case[2]
    split = by_leg[0][1]
    c = condition(b, split, legs)
    if c and split == by_leg[1][1]:
        other = "In the else branch, " if legs[1][-1] == "else" else f"When {c} is false, "
        return [(by_leg[j][0], (f"{h[5]}.{j}",), cue)
                for j, (h, cue) in enumerate(zip(legs, (f"When {c} is true, ", other), strict=True))]


def whole(b, i, leg, cue):
    n = using(b, i)
    if n is None:
        return
    e = b.events[n]
    v = b.v[e["place"]["local"]]
    if (not noncopy(e) or e["place"]["projection"] or e["fields"] or v["copy_type"]
            or v["guard_ref"] or b.site(n) != b.site(i) or b.events[i]["type"] != e["type"]
            or b.events[i]["repr"] != e["repr"] or v["ty"] != erased(e["type"])):
        return
    term = "resource" if e["repr"]["glue"] else "value"
    for t, name in anchors(b, e["place"]["local"]):
        if not source_dot(b, n, t.m, leg) or origin(b, n, t.m, t.m.binding) is None:
            continue
        loss = t.match([quote(f"{name}’s {term} has moved."), quote(f"You can’t use {name}.")],
                       [quote(f"{name} moved."), quote("Unusable.")])
        if (agreement(t, loss) == cue and all(not seq[j+1][0] for seq, (j, _) in
                                             zip(t.words, loss[1:], strict=True))):
            yield n, t.m.binding, name, loss


def position(b, local, read, size, roots):
    e = b.events[read]
    v = b.v[local]
    ty = v["ty"]
    step = only(e["place"]["projection"])
    if not isinstance(step, dict):
        return
    if "constant_index" in step:
        pos = step["constant_index"]["offset"]
        if (0 <= pos < size and not e["fields"] and ty == f"[{erased(e['type'])}; {size}]"
                and step == dict(constant_index=dict(from_end=False, min_length=size, offset=pos))):
            return pos, f"[{pos}]", f"element {pos} of a temporary array"
        return
    pos = step.get("field")
    if (pos is None or not 0 <= pos < size or step != dict(field=pos)
            or v.get("product_fields") != size or not only(e["fields"])):
        return
    field = e["fields"][0]
    if any(b.v[k.local].get("product_fields") != size
           or field_at(b.d.members[k], (pos,)) != field for _, k, _, _ in roots.values()):
        return
    if ty.startswith("(") and field == str(pos):
        return pos, f".{pos}", f"the {ord_name(pos)} field of a temporary tuple"
    if ty.isidentifier() and field.isidentifier():
        return pos, f".{field}", f"field {field} of a temporary {ty}"


def received(b, goal, pos, suffix, desc, arms, roots, t, name):
    m = t.m
    k = m.binding
    end = binding_end(b, goal.final, k)
    if (not end or m.line >= end or not dot(b, goal.final, m)
            or b.d.decls.get(k) != goal.initializer[6:10] or (k.start, k.stop) not in b.d.tokens[m.handle]
            or b.site(goal.final)["span"] != [k.start, k.stop]):
        return
    closing = only(num for num, physical in b.d.physical.items() if physical == end)
    line = quote(f"Move from {desc}.")
    hit = t.match(line, line)
    if not closing or agreement(t, hit) != "":
        return
    ids, refs = list(goal.steps), [hit]
    for i, leg, cue in arms:
        if i in roots:
            src = roots[i][2] + suffix
            hit = t.match(quote(f"{name} receives the value from {src} once the let ends on L{closing}."),
                          quote(f"{name} gets the value from {src} at binding (L{closing})."))
            if agreement(t, hit) != cue:
                return
            refs.append(hit)
        else:
            q = packet(b, i)
            if (b.events[i]["op"] != "Aggregate" or not q or q.shape["constants"] or pos not in q.operands
                    or q.shape["arity"] != b.v[q.local].get("product_fields")
                    or not noncopy(b.events[q.operands[pos]])
                    or b.events[q.operands[pos]]["type"] != b.events[goal.read]["type"]):
                return
            path = route(b, q, pos, goal, [goal], t, name, closing, leg)
            if not path or path[-1] != cue:
                return
            ids.extend(path[0])
            refs.extend(path[1])
    return ids, refs


def prove(b, local, goals):
    starts = b.defs[local]
    size = len(goals)
    init = goals[0].initializer
    if (len(starts) != 2 or size < 2 or any(g.initializer != init for g in goals)
            or any(b.events[i]["k"] != "Assignment" or b.events[i]["place"]["projection"]
                   or b.events[i]["fields"] or b.events[i]["successor"] or b.events[i]["unsize_slice"]
                   or erased(b.events[i]["type"]) != b.v[local]["ty"] for i in starts)):
        return
    arms = paths(b, starts, init)
    if not arms:
        return
    roots = {i: only(whole(b, i, leg, cue)) for i, leg, cue in arms if b.events[i]["op"] == "Use"}
    if not roots or not all(roots.values()):
        return
    ids = [*starts, *(m[0] for m in roots.values())]
    refs = [m[3] for m in roots.values()]
    seen = set()
    for g in goals:
        info = position(b, local, g.read, size, roots)
        siblings = {q.read for q in goals if q != g}
        if (not info or info[0] in seen or b.site(g.read) != b.site(g.final)
                or b.events[g.final]["unsize_slice"] or b.events[g.final]["fields"]
                or b.events[g.read]["repr"] != b.events[g.final]["repr"]
                or not alternatives(b, local, g.read, starts, sibling=siblings.__contains__)):
            return
        seen.add(info[0])
        part = only(p for t, name in deliveries(b, g)
                    if (p := received(b, g, *info, arms, roots, t, name)))
        if not part:
            return
        ids.extend(part[0])
        refs.extend(part[1])
    if len(set(ids)) == len(ids) and distinct(refs):
        record(b, ids, refs, "every field of a selected product delivered at binding", [])


def selected_products(b):
    groups = defaultdict(list)
    for i in b.kind["Assignment"]:
        if g := named(b, i):
            p = b.events[g.read]["place"]
            if b.scratch(p["local"]) and p["projection"]:
                groups[p["local"]].append(g)
    for local, goals in groups.items():
        prove(b, local, goals)
