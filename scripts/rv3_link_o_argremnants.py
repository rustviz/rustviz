"""Drops of an unnamed function argument on one of its pattern columns.

A receipt for the argument and the close must occupy the same column.
Resolve every pattern transfer, including copies and shared references,
then compare the moved subplaces with the arrivals at the static Drop.
The retained call can destroy the whole input, a field, or the one
contiguous part left in a fixed-size array.
"""
from rv3_boundaries import edges
from rv3_contact import column, indefinite, on_site
from rv3_departures import routes
from rv3_destruction import single_runtime, verify_retained
from rv3_link_numbered import pattern, uncued
from rv3_link_o_projections import binding
from rv3_link_parameter_patterns import children, path, single
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row


def retained(b, i):
    e = b.events[i]
    p = e["place"]
    at = e["at"]
    bb = b.blocks[at[0]]
    v = b.v[p["local"]]
    if (not v["arg"] or v["ref"] or v["copy_type"] or not v["needs_drop"] or p["projection"]
            or not e["normal"] or not e["tracked"] or not e["drop_live"] or not e["glue"] or e["replace"]
            or e["initialized"] != [p] or p in e["absent"] or p not in e["glue_paths"] or e["drop_origins"]
            or bb["end"] != at or not bb["real"] or bb["cleanup"] or edges(b, at) != [tuple(e["normal"])]
            or routes(b.d, b.raw).origins(at) != {None} or outcomes(b, at[0])):
        return
    site = b.site(i)
    body = only(h for h in b.d.hir["body"] if h[4] == b.body)
    if (not body or site["line"] != body[3] or site["span"] != [body[1] - 1, body[1]]
            or site["span"] != site["callsite"] or b.source(i) != "}" or site["macros"] or site["lowering"]):
        return
    n = only(b.peers(at, "RuntimeDrop"))
    if (n is None or b.rows[n]["rule"] or b.reasons[n] or b.rows[n]["lane"] != "normal"
            or b.site(n) != site or written_row(b, n) != body[3]):
        return
    r = b.events[n]
    graph = {u["bb"]: u for u in b.raw["runtime_graph"]}
    node = only(g for g in graph.values() if g["at"] == at and not g["cleanup"])
    if (r["guard"] or r["variant_gate"] or r["pointer"] or r["saved"] or r["place"]["local"] != p["local"]
            or not node or len(graph) != len(b.raw["runtime_graph"]) or node["flag"] or node["dispatch"]
            or node["box"] or node["op"] != "drop" or node["bb"] != r["runtime"][0]
            or any(x not in graph for x in node["targets"])
            or only(x for x in node["targets"] if not graph[x]["cleanup"]) is None
            or verify_retained(b, e, r, graph) != r["place"]):
        return
    return n


def remains(b, a, i, n, moves):
    """Check every predecessor, not just the union of possible moves."""
    e = b.events[i]
    lost = [b.events[j]["place"] for j in moves]
    if (len(lost) != len(e["absent"]) or any(lost.count(p) != 1 for p in e["absent"])
            or not e["arrivals"]):
        return
    for u in e["arrivals"]:
        parts = u["parts"]
        if (not u["via"] or u["via"][-1] != e["at"][0] or not u["any"] or not u["root"] or u["absent"]
                or u["whole"] == bool(moves) or len(parts) != len(lost)
                or any(not only(v for v in parts if v["place"] == p and v["absent"] and not v["init"]) for p in lost)):
            return
    l = e["place"]["local"]
    r = b.events[n]
    if not lost:
        if (r["type"] == b.v[l]["ty"] and not r["fields"] and single_runtime(b, i) == n
                and e["glue_paths"] == [e["place"]]):
            return "the value in argument " + str(l)
        return
    if (not (label := path(b, a, n, r["type"])) or any(len(p["projection"]) != 1 for p in lost)
            or len(r["place"]["projection"]) != 1):
        return
    step = r["place"]["projection"][0]
    if not isinstance(step, dict):
        return
    if "field" in step:
        if (any(not isinstance(p["projection"][0], dict) or "field" not in p["projection"][0]
                or p == r["place"] or p not in e["glue_paths"] for p in lost)
                or len(e["glue_paths"]) != len(lost) + 1
                or any(b.events[j]["fields"] == r["fields"] for j in moves)):
            return
        return label
    if (part := step.get("subslice")) and e["glue_paths"] == [e["place"]]:
        indices = [p["projection"][0].get("constant_index") for p in lost]
        if not all(indices):
            return
        size = only({x["min_length"] for x in indices})
        # path() also checks the element type and exact result length.
        if (size and not any(x["from_end"] for x in indices)
                and sorted(x["offset"] for x in indices) == [j for j in range(size)
                                                           if not part["from"] <= j < part["to"]]):
            return label


def proof(b, i, n, a, slot):
    pos, row, _ = slot
    e = b.events[i]
    l = e["place"]["local"]
    members = list(children(b, a, row))
    uses = [j for j in b.users[l] if j != i]
    if (not members or pos != l or b.defs[l] or any(b.events[k]["at"][0] != 0 for k in uses) or sorted(j for j, *_ in members) != sorted(uses)
            or any(b.site(j) != b.site(w) or via for j, w, t, text, via in members)):
        return
    moves = [j for j in uses if b.events[j]["k"] == "Move"]
    if not (label := remains(b, a, i, n, moves)):
        return
    via = [a]
    witnesses = []
    for j, w, t, text, _ in members:
        m = t.m
        key = m.binding
        d = b.events[w]["place"]["local"]
        token = binding(b, key, d)
        ref = b.events[j]["k"] == "Borrow"
        if (not token or token[-1] != ("ref" if ref else "value") or not b.d.on_branch(m)
                or b.d.stroke_lanes.get(m.id, "") or b.site(j)["lowering"]):
            return
        via.extend([j, w])
        if not ref:
            receipt = single(t, text)
            if not receipt:
                return
            witnesses.append(receipt)
    for j, w, t, text, _ in members:
        m = t.m
        d = m.binding.local
        start = single(t, f"The caller passes {indefinite(b.v[l])} as argument {pos}."
                       if b.events[j]["k"] == "Borrow" else text)
        if not start:
            continue
        end = only(x for x in b.kind["ScopeEnd"] if b.events[x]["place"] == b.events[w]["place"]
                   and b.site(x) == dict(b.site(i), ends_slot=d) and b.rows[x]["lane"] == "normal")
        if end is None:
            continue
        for u in b.participants[d]:
            z = u.m
            if (z.role != "dot" or z.end != z.line or z.binding != m.binding or z.lane
                    or z.endpoints != m.endpoints or z.handle != m.handle or column(b, d, z) != m.binding.name
                    or b.d.stroke_lanes.get(z.id, "") or not b.d.on_branch(z) or not on_site(b, i, z)):
                continue
            drop = quote("Rust drops " + label + ".")
            full = [quote(f"Argument {pos} goes out of scope."), drop]
            brief = [quote(f"Argument {pos} leaves scope."), drop]
            hit = u.match(full, brief, context=uncued)
            if hit and all(seq.count(seq[k]) == seq.count(seq[k+1]) == 1
                           for seq, (k, _) in zip(u.words, hit[1:], strict=True)):
                yield [hit, start, *(v for v in witnesses if v != start)], [*via, end]


def run(b):
    if b.raw["kind"] != "Fn" or not b.kind["Parameter"]:
        return
    for i in b.kind["DropSite"]:
        e = b.events[i]
        if (b.rows[i]["rule"] or b.reasons[i] or b.rows[i]["lane"] != "normal"
                or not b.v[e["place"]["local"]]["arg"]):
            continue
        a = only(b.peers([0, 0], "Parameter", e["place"]))
        if a is None or not (slot := pattern(b, a)) or (n := retained(b, i)) is None:
            continue
        if result := only(proof(b, i, n, a, slot)):
            hits, via = result
            b.record([i, n], hits, "destruction of the remaining argument on a pattern binding", via=via)
