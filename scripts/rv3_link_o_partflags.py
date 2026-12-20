"""Drop flags for particular array elements and product fields.

At the one normal site, every step either drops a part directly or
branches on its own flag and rejoins immediately after that drop. Check
each part against its exact Explain and Brief receipts, including the
unconditional siblings. No path through a variant or a Box is inferred.
"""
import re

from rv3_boundaries import edges
from rv3_contact import column, field_at, on_site, qualifier
from rv3_departures import routes
from rv3_destruction import path_context, verify_retained
from rv3_link_o_boxonly import contrary
from rv3_link_o_parts import array, omitted
from rv3_link_o_projections import binding
from rv3_link_o_replaced import writer
from rv3_link_payloads import agreement
from rv3_flag_words import neighbors
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import tuple_fields


def sequence(b, i):
    e = b.events[i]
    at, p = e["at"], e["place"]
    l = p["local"]
    v = b.v[l]
    bb = b.blocks[at[0]]
    s = b.site(i)
    if (p["projection"] or not b.root(l) or not v["user"] or v["guard_ref"] or not v["needs_drop"]
            or not e["glue"] or not e["tracked"] or not e["drop_live"] or not e["glue_paths"]
            or p not in e["initialized"] or p in e["absent"] or not e["arrivals"]
            or s["macros"] or s["lowering"] or s["span"] != s["callsite"]
            or not e["replace"] and b.source(i) != "}" or b.rows[i]["lane"] != "normal"
            or bb["end"] != at or bb["cleanup"] or not bb["real"] or not e["normal"]
            or edges(b, at) != [tuple(e["normal"])] or contrary(b, i)):
        return
    runs = list(b.peers(at, "RuntimeDrop"))
    if not any(b.events[j]["guard"] for j in runs) or routes(b.d, b.raw).origins(at) != {None}:
        return
    graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"]) or 0 not in graph
            or any(k not in graph for x in graph.values() for k in x["targets"])):
        return
    inside = {k for k, x in graph.items() if x["at"] == at and not x["cleanup"]}
    entry = {j for k, x in graph.items() if k not in inside and not x["cleanup"]
             for j in x["targets"] if j in inside}
    start = only(entry | (inside & {0}))
    steps, flags = {}, set()
    for j in runs:
        r = b.events[j]
        k, place = r["runtime"][0], r["place"]
        guard = r["guard"]
        if (b.rows[j]["rule"] or b.reasons[j] or k not in inside or place["local"] != l
                or not place["projection"] or r["variant_gate"] or r["saved"] or r["pointer"]
                or graph[k]["flag"] or graph[k]["box"] or graph[k]["dispatch"]
                or guard and guard["switch"] not in inside or verify_retained(b, e, r, graph) != place):
            return
        nxt = only(t for t in graph[k]["targets"] if not graph[t]["cleanup"])
        if nxt is None or nxt == k:
            return
        if guard:
            u = guard["switch"]
            if (guard["off"] != nxt or guard["flag"] in flags or u == k or graph[u]["dispatch"]
                    or graph[u]["box"] or place not in e["initialized"] or place not in e["absent"]):
                return
            states = [only(x for x in a["parts"] if x["place"] == place) for a in e["arrivals"]]
            if (not all(x and (x["init"] or x["absent"]) for x in states)
                    or not any(x["init"] for x in states) or not any(x["absent"] for x in states)):
                return
            flags.add(guard["flag"])
        else:
            u = k
            if place in e["absent"]:
                return
        if u in steps:
            return
        steps[u] = (j, k, nxt)
    order, seen = [], set()
    while start in steps:
        j, k, nxt = steps.pop(start)
        if start in seen or k in seen:
            return
        seen.update((start, k))
        order.append(j)
        start = nxt
    if start not in inside and not steps and seen == inside:
        return order, l


def elements(b, i, runs, t, label, path, cue):
    l = b.events[i]["place"]["local"]
    ty = re.fullmatch(r"\[(.+); (\d+)\]", b.v[l]["ty"])
    if not ty:
        return
    used = set()
    hits = []
    for j in runs:
        r = b.events[j]
        parts = r["place"]["projection"]
        if not r["guard"]:
            name = array(b, i, [j], label)
            if not name:
                return
            sub = parts[0]["subslice"]
            slots = set(range(sub["from"], sub["to"]))
            full = brief = quote(f"Rust drops {name}.")
        else:
            idx = parts[0].get("constant_index") if isinstance(parts[0], dict) else None
            if (not idx or idx["from_end"] or idx["min_length"] != int(ty[2])
                    or not 0 <= idx["offset"] < int(ty[2])):
                return
            pos = idx["offset"]
            slots = {pos}
            name = f"{label}[{pos}]"
            if parts[1:]:
                pair = tuple_fields(ty[1])
                part = only(parts[1:])
                if (not pair or not isinstance(part, dict) or part.get("field") not in (0, 1)
                        or r["fields"] != [str(part["field"])] or pair[part["field"]] != r["type"]):
                    return
                name += "." + str(part["field"])
            elif r["fields"] or r["type"] != ty[1]:
                return
            full = quote(f"Rust checks a drop flag before dropping {name}.")
            brief = quote(f"{name} dropped only if its flag is set.")
        hit = t.match(full, brief, context=path)
        if used & slots or agreement(t, hit) != cue:
            return
        used.update(slots)
        hits.append(hit)
    return hits, int(ty[2])


def child(b, i, j, parent, name, head):
    l = parent.binding.local
    if b.events[j]["guard"]:
        full = quote(f"Rust checks a drop flag and drops {name} only if it still holds a value.")
        brief = quote(f"{name} dropped if initialized.")
    else:
        full = quote(f"The value in {name} is dropped here.")
        brief = quote(f"{name} dropped.")
    for t in b.participants[l]:
        m = t.m
        if (m.role == "dot" and m.endpoints == (m.handle, None) and m.end == m.line
                and m.binding == parent.binding and m.lane == parent.lane and on_site(b, i, m)
                and b.d.stroke_lanes.get(m.id, m.lane) == m.lane and column(b, l, m, field=True) == name):
            hit = t.match(full, brief, context=qualifier(b, i))
            if agreement(t, hit) == head:
                yield hit


def fields(b, i, runs, t, label, check):
    """Read the summary on the parent dot and an exact sentence on every field dot."""
    m = t.m
    l = m.binding.local
    size = b.v[l].get("product_fields")
    if not size:
        return
    labels = {}
    for j in runs:
        r = b.events[j]
        steps = r["place"]["projection"]
        if not all(isinstance(step, dict) and set(step) == {"field"} for step in steps):
            return
        idx = tuple(step["field"] for step in steps)
        if (not 0 <= idx[0] < size or len(r["fields"]) != len(idx)
                or any(field_at(b.d.members[m.binding], idx[:k+1]) != name
                       or name.isdecimal() and name != str(idx[k]) for k, name in enumerate(r["fields"]))
                or any(path[:len(idx)] == idx or idx[:len(path)] == path for path in labels)):
            return
        labels[idx] = label + "." + ".".join(r["fields"])
    if list(labels) != sorted(labels) or len(set(labels.values())) != len(labels):
        return
    if all(len(pos) == 1 for pos in labels):
        moved = omitted(b, i, {pos[0]: name for pos, name in labels.items()}, m)
        if not moved:
            return
        gone = quote(moved[0] + " was moved out.")
        full = [quote(f"The remaining fields of {label} are dropped."), gone]
        brief = [gone, quote(f"Remaining fields of {label} dropped.")]
        via = [moved[1]]
    else:
        switched = [name for name, j in zip(labels.values(), runs) if b.events[j]["guard"]]
        direct = [name for name, j in zip(labels.values(), runs) if not b.events[j]["guard"]]
        if (len(switched) != 1 or len(direct) != 2 or set(e[0] for e in labels) != set(range(size))
                or not all(a in b.events[i]["initialized"] for a in b.events[i]["absent"])):
            return
        full = brief = [quote(f"Rust drops {switched[0]} only if it still holds a value."),
                        quote("Rust drops " + " and ".join(direct) + ".")]
        via = []
    hit = t.match(full, brief, context=check)
    head = agreement(t, hit)
    if head in (None, "On this path, "):
        return
    rest = [only(child(b, i, j, m, name, head)) for j, name in zip(runs, labels.values())]
    if all(rest) and len({h[0] for h in [hit, *rest]}) == len(rest) + 1:
        return [hit, *rest], via


def receipts(b, i, runs, l):
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end or not on_site(b, i, m)
                or not binding(b, m.binding, l) or not (label := column(b, l, m))
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane or not (path := path_context(b, i, t))
                or label != path[0] or any(h != i and b.events[h]["k"] == "DropSite"
                                         and written_row(b, h) == m.line for h in b.users[l])):
            continue
        if b.v[l]["ty"].startswith("["):
            full = quote(f"Rust checks which parts of {label} still need dropping.")
            brief = quote(f"Only initialized parts of {label} are dropped.")
            hit = t.match(full, brief, context=path[1])
            head = agreement(t, hit)
            if head in (None, "On this path, "):
                continue
            if parts := elements(b, i, runs, t, label, path[1], head):
                rest, length = parts
                hits = [hit, *rest]
                if rest and neighbors(t, label, hits, replace=b.events[i]["replace"], length=length):
                    yield hits, [], "drop flags for individual array elements"
        elif result := fields(b, i, runs, t, label, path[1]):
            yield result[0], result[1], "drop flags on the corresponding field dots"


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (seq := sequence(b, i)):
            continue
        via = []
        if b.events[i]["replace"]:
            w = writer(b, i)
            if w is None:
                continue
            via.append(w)
        runs, l = seq
        result = only(receipts(b, i, runs, l))
        if result:
            hits, moved, why = result
            b.record([i, *runs], hits, why, via=[*via, *moved])
