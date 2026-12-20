"""A whole move on one path and the only payload moved on the other.

An elaborated destructor may remain behind both a flag and a tag test.
Check incoming states and the complete dispatch separately. No event is
exempted. Read the two sentences at the actual close in both styles.
"""
from rv3_boundaries import edges
from rv3_contact import column, on_site
from rv3_departures import routes
from rv3_destruction import path_context
from rv3_inventory import postdominates
from rv3_link_branch_ends import decision
from rv3_link_o_exhausted import moved
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_transfers import using


def checked(b, k, starts):
    """The only extra checked edge allowed is to the later match arm."""
    block = b.blocks[k]
    if not block["real"] or block["cleanup"] or not block["checked"]:
        return False
    if block["checked_targets"] == block["targets"]:
        return True
    other = only(pt for pt in starts if pt != (k, 0))
    return ((k, 0) in starts and other and block["end"] == [k, 0]
            and len(block["targets"]) == 1 and block["checked_targets"] == block["targets"] + [list(other)])


def entries(b, i):
    """Require two complete paths from the argument test to this drop."""
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    end = e["at"][0]
    j = only(n for n in b.kind["Assignment"] if b.events[n].get("op") == "Discriminant"
             and b.events[n].get("input") == p)
    if (j is None or b.events[j]["at"][0] != 0 or end == 0 or b.pred.get((0, 0))
            or b.defs.get(l) or p not in e["absent"] or p not in e["initialized"]):
        return
    table = b.events[j].get("variants")
    if (not table or len(table) != 2 or {v["index"] for v in table} != {0, 1}
            or len({v["name"] for v in table}) != 2 or len({v["tag"] for v in table}) != 2):
        return
    first = b.blocks[0]
    starts = set(edges(b, first["end"]))
    if len(starts) != 2 or not checked(b, 0, starts) or not checked(b, end, starts):
        return
    used, legs, via = {0, end}, {}, set()
    arrivals = set()
    for v in table:
        part = dict(local=l, projection=[{"downcast": v["index"]}, {"field": 0}])
        if (v["destructor"] is not False or v["empty"] is not False or v["arity"] != 1 or v["glue"] != [0]
                or v["parts"] != [part]):
            return
        k = dict(first["switch"]).get(v["tag"], first["otherwise"])
        test = decision(b, 0, k)
        if ((k, 0) not in starts or not test or test[0] != ("variant", v["name"], 0, k, j)):
            return
        operand = b.events[test[1][0]]
        if operand["k"] != "Move" or not operand["move_out"]:
            return
        via.update(test[1])
        path = [0]
        while k != end:
            if (k in used or not checked(b, k, starts)
                    or b.pred[k, 0] != {tuple(b.blocks[path[-1]]["end"])}):
                return
            used.add(k)
            path.append(k)
            step = only(edges(b, b.blocks[k]["end"]))
            if not step or step[1]:
                return
            k = step[0]
        path.append(end)
        if len(path) < 3:
            return
        # Check the full predecessor history exported by rustc, including
        # the actual move path states at this particular arrival.
        state = only(a for a in e["arrivals"] if a["via"] == path)
        mv = only(n for n in b.kind["Move"] if b.events[n]["place"]["local"] == l
                  and b.events[n]["at"][0] in path[1:-1])
        if not state or mv is None or not moved(b, e, mv) or state["whole"]:
            return
        # Each partial history has a unique extension here. The state
        # at the merge must agree on all suffixes of that path.
        for offset in range(len(path) - 1):
            suffix = path[offset:]
            if only(a for a in e["arrivals"] if a["via"] == suffix) != dict(state, via=suffix):
                return
            arrivals.add(tuple(suffix))
        m = b.events[mv]
        dst = only(b.peers(m["at"], "Assignment"))
        if (dst is None or using(b, dst) != mv or b.events[dst]["type"] != m["type"]
                or b.events[dst]["successor"] is not None):
            return
        via.add(dst)
        whole = m["place"] == p
        if whole:
            if not state["absent"] or state["root"] or state["any"] or m["type"] != b.v[l]["ty"]:
                return
        else:
            field = only(z for z in state["parts"] if z["place"] == part)
            if (m["place"] != part or state["absent"] or not state["root"] or not state["any"]
                    or not field or field["init"] or not field["absent"]):
                return
        # A reborrow confined to this field before its move cannot
        # reinitialize the root. Refuse any other access to the slot.
        for n in b.users[l]:
            q = b.events[n]
            if n != mv and q["at"][0] in path[1:-1]:
                if (q["k"] != "Borrow" or q["place"] != part or
                        (path.index(q["at"][0]), q["at"][1]) >= (path.index(m["at"][0]), m["at"][1])):
                    return
        if whole in legs:
            return
        via.add(mv)
        legs[whole] = v, tuple(b.blocks[path[-2]]["end"])
    if (len(arrivals) != len(e["arrivals"]) or set(legs) != {True, False} or {prev for v, prev in legs.values()} != b.pred[end, 0]
            or any(n != i and b.events[n]["at"][0] in (0, end) for n in b.users[l])):
        return
    return legs, sorted(via)


def dispatch(b, i, n, legs):
    """One flag, one variant test and exactly one guarded destructor."""
    e, r = b.events[i], b.events[n]
    p = e["place"]
    at = e["at"]
    kept = r["runtime"][0]
    gate = r["variant_gate"]
    if (not gate or r["runtime"] != [kept, 0] or r["fields"] != [] or r["guard"] or r["pointer"] or r["saved"] or r["place"] != p
            or r["type"] != b.v[p["local"]]["ty"] or not r["glue"] or r["cleanup"]
            or gate["subject"] != p or gate["flag"] < len(b.v)):
        return
    graph = {g["bb"]: g for g in b.raw["runtime_graph"]}
    inside = {k for k, g in graph.items() if g["at"] == at and not g["cleanup"]}
    entry = only(k for k in inside if graph[k]["flag"])
    tag = gate["switch"]
    if (entry is None or len(graph) != len(b.raw["runtime_graph"]) or len(inside) != 3
            or inside != {entry, tag, kept} or any(t not in graph for g in graph.values() for t in g["targets"])):
        return
    if 0 in inside or not postdominates(b.raw, at, entry):
        return
    start, test, drop = graph[entry], graph[tag], graph[kept]
    flag = start["flag"]
    done = flag["off"]
    if (flag["local"] < len(b.v) or flag["local"] == gate["flag"] or flag["on"] != tag
            or done in inside or done not in graph or graph[done]["cleanup"]
            or start["op"] != "switch" or start["dispatch"] or start["box"]
            or sorted(start["targets"]) != sorted([done, tag])
            or test["op"] != "switch" or test["dispatch"] != gate or test["flag"] or test["box"]
            or drop["op"] != "drop" or drop["flag"] or drop["dispatch"] or drop["box"]
            or sorted(test["targets"]) != sorted([done, kept])
            or [u for u in drop["targets"] if not graph[u]["cleanup"]] != [done]):
        return
    incoming = {k: {u for u, g in graph.items() if k in g["targets"]} for k in inside}
    if (not incoming[entry] or incoming[entry] & inside or incoming[tag] != {entry}
            or incoming[kept] != {tag} or any(graph[u]["cleanup"] for u in incoming[entry])):
        return
    # With the whole value gone, there is no initialized root. With the
    # root live, the payload that moved must lead directly past the drop.
    want = {(v["index"], v["name"], v["tag"], kept if whole else done)
            for whole, (v, _) in legs.items()}
    return len(gate["tags"]) == 2 and want == {
        (v["variant"], v["name"], v["tag"], v["target"]) for v in gate["tags"]}


def prove(b, i):
    e = b.events[i]
    p, at = e["place"], e["at"]
    l = p["local"]
    v = b.v[l]
    if (p["projection"] or not v["arg"] or not v["user"] or not b.root(l)
            or not v["needs_drop"] or v["copy_type"] or v["guard_ref"]
            or not e["tracked"] or not e["drop_live"] or not e["glue"] or e["glue_paths"] != [p]
            or e["drop_origins"] or e["replace"] or not e["normal"] or not e["arrivals"]
            or not b.blocks[at[0]]["real"] or b.blocks[at[0]]["cleanup"] or b.blocks[at[0]]["end"] != at
            or edges(b, at) != [tuple(e["normal"])] or b.rows[i]["lane"] != "normal"
            or any(j != i and b.events[j]["place"]["local"] == l for j in b.kind["DropSite"])):
        return
    n = only(b.peers(at, "RuntimeDrop"))
    if n is None or b.rows[n]["rule"] or b.reasons.get(n) or b.rows[n]["lane"] != "normal":
        return
    site = b.site(i)
    if (site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or routes(b.d, b.raw).origins(at) != {None}):
        return
    proof = entries(b, i)
    if proof and dispatch(b, i, n, proof[0]):
        return n, proof[1]


def receipt(b, i):
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or m.lane or not m.hit
                or not all(len(seq) == 2 for seq in t.words) or m.endpoints != (m.handle, None)
                or not on_site(b, i, m) or not binding(b, m.binding, l)
                or not (name := column(b, l, m)) or not (ctx := path_context(b, i, t, None))
                or ctx[0] != name):
            continue
        s = quote(name)
        hit = t.match(["Parameter " + s + r" goes out of scope when the function returns\.",
                       "There’s nothing left in " + s + r" to drop\."],
                      [s + r" goes out of scope on return\.", "Nothing to drop in " + s + r" here\."],
                      context=ctx[1])
        if agreement(t, hit) == "":
            yield hit


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons.get(i):
            continue
        if (proof := prove(b, i)) and (hit := only(receipt(b, i))):
            n, via = proof
            b.record([i, n], [hit], "drop bypassed after whole or sole payload moves", via=via)
