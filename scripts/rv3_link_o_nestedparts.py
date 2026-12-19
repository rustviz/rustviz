"""Ordered drops of nested fields and single array elements in a product.

Check every ordinary runtime block, including an interleaved Box::drop.
Require an explicit list of the remaining values and a separate Box
caption on the same path whenever the Box destructor runs.
"""
from rv3_boundaries import edges
from rv3_contact import anchors, column, field_at, on_site
from rv3_departures import routes
from rv3_destruction import path_context, verify_retained
from rv3_inventory import postdominates, runtime_place
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_returnflags import departure
from rv3_link_payloads import agreement
from rv3_observe import LEND, WRITERS, only, quote
from rv3_paths import written_row
from rv3_transfers import noncopy


def sequence(b, i):
    """Follow one complete chain with a single entry and one normal exit."""
    e = b.events[i]
    p, at = e["place"], e["at"]
    l = p["local"]
    size = b.v[l].get("product_fields")
    if (not size or p["projection"] or not b.root(l) or not b.v[l]["user"]
            or b.v[l]["guard_ref"] or not b.v[l]["needs_drop"] or not e["absent"]
            or not e["glue"] or not e["tracked"] or not e["drop_live"] or not e["glue_paths"]
            or p not in e["initialized"] or e["replace"] or not e["normal"]
            or b.rows[i]["lane"] != "normal" or not e["arrivals"]):
        return
    site, bb = b.site(i), b.blocks[at[0]]
    if (site["macros"] or site["lowering"] or site["span"] != site["callsite"] or b.source(i) != "}"
            or not bb["real"] or bb["cleanup"] or bb["end"] != at
            or edges(b, at) != [tuple(e["normal"])] or contrary(b, i)):
        return
    for a in e["arrivals"]:
        if (not a["root"] or not a["any"] or a["whole"] or a["absent"]
                or [x["place"] for x in a["parts"] if x["absent"]] != e["absent"]
                or any(x["init"] == x["absent"] for x in a["parts"])):
            return
    runs = list(b.peers(at, "RuntimeDrop"))
    if (len(runs) != 2 or any(b.rows[n]["rule"] or b.reasons[n] for n in runs)
            or any(item["local"] != l for item in e["glue_paths"])):
        return
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"]) or 0 not in graph
            or any(k not in graph for u in graph.values() for k in u["targets"])):
        return
    inside = {k for k, u in graph.items() if u["at"] == at and not u["cleanup"]}
    enter = {v for k, u in graph.items() if k not in inside and not u["cleanup"]
             for v in u["targets"] if v in inside}
    k = only(enter | (inside & {0}))
    seen, order, keys = set(), [], []
    box = None
    while k in inside:
        node = graph[k]
        if (k in seen or node["dispatch"] or node["flag"] or not postdominates(b.raw, at, k)):
            return
        seen.add(k)
        if node["op"] == "box":
            q = node["box"]
            if (box is not None or not q or q["pointer"] or q["receiver"] < len(b.v) or q["borrow"][0] != k
                    or q["method"] not in {"std::ops::Drop::drop", "core::ops::drop::Drop::drop"}):
                return
            place = runtime_place(b.raw, q)
            if not place or place not in e["initialized"] or len(place["projection"]) != 1:
                return
            box = place
        elif node["op"] == "drop" and not node["box"]:
            n = only(n for n in runs if b.events[n]["runtime"][0] == k)
            if n is None:
                return
            r = b.events[n]
            place = r["place"]
            if (r["pointer"] or r["saved"] or r["guard"] or r["variant_gate"]
                    or verify_retained(b, e, r, graph) != place):
                return
            order.append(n)
        else:
            return
        path = place["projection"]
        if (place["local"] != l or not path or "field" not in path[0]
                or not 0 <= path[0]["field"] < size or place in e["absent"]):
            return
        keys.append(path[0]["field"])
        k = only(v for v in node["targets"] if not graph[v]["cleanup"])
        if k is None:
            return
    if (inside == seen and set(runs) == set(order) and keys == sorted(set(keys))
            and any(len(b.events[n]["place"]["projection"]) == 2 for n in order)):
        return order, box


def transferred(b, i, missing):
    """No conflicting access between the disjoint move and this site."""
    l = missing["local"]

    def sibling(j):
        event = b.events[j]
        if event["k"] not in WRITERS | LEND | {"Move", "ScopeEnd", "DropSite"}:
            return True
        left, right = event["place"]["projection"], missing["projection"]
        return left and "field" in left[0] and left[0] != right[0]

    return only(j for j in b.users[l] if noncopy(b.events[j]) and b.events[j]["place"] == missing
                and not b.site(j)["macros"] and b.site(j)["span"] == b.site(j)["callsite"]
                and b._reaches(j, i, sibling=sibling))


def resolve(b, i, order, box, m, label):
    e = b.events[i]
    members = b.d.members[m.binding]
    size = b.v[e["place"]["local"]]["product_fields"]
    gone, moves, arrays = [], [], {}
    for missing in e["absent"]:
        path = missing["projection"]
        if (missing in e["initialized"] or missing["local"] != e["place"]["local"] or len(path) not in (1, 2)
                or "field" not in path[0] or not 0 <= path[0]["field"] < size):
            return
        parent = dict(local=missing["local"], projection=path[:-1])
        if parent not in e["initialized"]:
            return
        j = transferred(b, i, missing)
        if j is None:
            return
        moves.append(j)
        key = path[0]["field"]
        field = field_at(members, (key,))
        if not field:
            return
        first = label + "." + field
        names = [field]
        if len(path) == 1:
            gone.append(first)
        elif path[1] == "deref":
            if not box or path[:1] != box["projection"]:
                return
            gone.append("*" + first)
        elif "field" in path[1]:
            child = field_at(members, (key, path[1]["field"]))
            if not child:
                return
            names.append(child)
            gone.append(first + "." + child)
        elif "constant_index" in path[1]:
            idx = path[1]["constant_index"]
            if (idx["from_end"] or idx["min_length"] != 2 or idx["offset"] not in (0, 1)
                    or key in arrays or parent == box):
                return
            arrays[key] = idx["offset"], b.events[j]["type"]
        else:
            return
        if names != b.events[j]["fields"]:
            return
    omitted = only(gone)
    if not omitted or (box is not None) != omitted.startswith("*"):
        return
    kept = []
    for n in order:
        r = b.events[n]
        path = r["place"]["projection"]
        key = path[0]["field"]
        field = field_at(members, (key,))
        if not field:
            return
        part = label + "." + field
        names = [field]
        if len(path) == 2 and dict(local=r["place"]["local"], projection=path[:1]) not in e["initialized"]:
            return
        if len(path) == 2 and "subslice" in path[1]:
            if key not in arrays:
                return
            off, ty = arrays.pop(key)
            start = 1 - off
            if (path[1]["subslice"] != {"from": start, "to": start + 1, "from_end": False}
                    or r["type"] != "[" + ty + "; 1]"):
                return
            part += "[" + str(start) + "]"
        elif len(path) == 2 and "field" in path[1]:
            child = field_at(members, (key, path[1]["field"]))
            if not child:
                return
            names.append(child)
            part += "." + child
        elif len(path) != 1:
            return
        if r["fields"] != names or part in kept or part == omitted:
            return
        kept.append(part)
    if not arrays:
        return kept, omitted, moves


def box_receipt(b, i, parent, dep, path, name, accept):
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or not m.hit or m.line != parent.line or m.end != m.line
                or m.endpoints != (m.handle, None) or m.binding != parent.binding
                or m.lane != parent.lane or b.d.stroke_lanes.get(m.id, m.lane) != m.lane
                or not routes(b.d, b.raw).lane(m, dep.span if dep else None)
                or column(b, l, m, field=True) != name):
            continue
        hit = t.match(quote("Rust runs the Box destructor for " + name + " here."),
                      "[Bb]ox" + quote(" destructor for " + name + " runs."), context=accept)
        if agreement(t, hit) == path:
            yield hit


def captions(b, i, order, box, dep):
    l = b.events[i]["place"]["local"]
    for t, label in anchors(b, l):
        m = t.m
        if (m.role != "dot" or not m.hit or m.endpoints != (m.handle, None) or m.line != m.end
                or not binding(b, m.binding, l) or m.line != (dep.line if dep else written_row(b, i))
                or not (where := path_context(b, i, t, dep)) or where[0] != label
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane
                or (not dep and not on_site(b, i, m)) or (dep and not m.lane)):
            continue
        data = resolve(b, i, order, box, m, label)
        if not data:
            continue
        kept, gone, moves = data
        words = [quote("Rust drops " + " and ".join(kept) + "."), quote(gone + " was moved out.")]
        hit = t.match(words, words, context=where[1])
        path = agreement(t, hit)
        if (path in (None, "On this path, ") or dep and not path
                or any(seq.count(seq[j + 1]) != 1 for seq, (j, _) in zip(t.words, hit[1:], strict=True))):
            continue
        hits = [hit]
        if box:
            destructor = only(box_receipt(b, i, m, dep, path, gone[1:], where[1]))
            if not destructor:
                continue
            hits.append(destructor)
        yield hits, moves


def run(b):
    if not b.kind["RuntimeDrop"]:
        return
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (parts := sequence(b, i)):
            continue
        e = b.events[i]
        deps = routes(b.d, b.raw).origins(e["at"])
        if len(deps) != 1:
            continue
        dep, = deps
        steps = departure(b, dep) if dep else ([],)
        if steps and (witness := only(captions(b, i, *parts, dep))):
            hits, moves = witness
            rows = {dep.line: "destruction on return"} if dep else {}
            b.record([i, *parts[0]], hits, "ordered drops of nested product parts", via=[*moves, *steps[0]], rows=rows)
