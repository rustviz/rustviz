"""Static drop sites after all live payloads have moved.

At a join rustc's may-initialized set can include the same move path
as its may-absent set. Check the last discriminant and intervening
moves on every real history, or a complete cut of whole moves. Also
require the absence of any destructor at this site after elaboration.
"""
from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_contact import column, on_site
from rv3_departures import routes
from rv3_destruction import path_context, selected_tags
from rv3_inventory import unoccupied
from rv3_link_branch_ends import decision
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_returnflags import departure
from rv3_link_payloads import agreement
from rv3_observe import WRITERS, only, quote
from rv3_paths import joint, written_row
from rv3_transfers import noncopy


def moved(b, e, n):
    m = b.events[n]
    return (noncopy(m) and m["repr"]["glue"] and m["place"] in e["absent"] and b.rows[n]["lane"] == "normal"
            and b.blocks[m["at"][0]]["real"] and not b.blocks[m["at"][0]]["cleanup"])


def consumed(b, i):
    """Reach a real move of each drop-bearing part before any definition."""
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    parts = e["glue_paths"]
    if (not all(x in e["absent"] and x["local"] == l for x in parts)
            or any(any(isinstance(q, dict) and "downcast" in q for q in x["projection"]) for x in parts)):
        return
    indices = set()
    todo = [(tuple(e["at"]), frozenset(range(len(parts))))]
    seen = set()
    while todo:
        point, left = todo.pop()
        if (point, left) in seen:
            continue
        seen.add((point, left))
        k, j = point
        prev = [(k, j - 1)] if j else [u for u in b.pred[point] if point in edges(b, list(u))]
        if point == (0, 0) or not prev:
            return
        for u in prev:
            pending = set(left)
            for n in b.peers(list(u), WRITERS | {"Move", "DropSite", "Reservation", "Borrow", "ScopeEnd"}):
                m = b.events[n]
                if m["place"]["local"] != l:
                    continue
                if (not moved(b, e, n) or m["place"] not in parts
                        or m["place"] == p and erased(m["type"]) != b.v[l]["ty"]):
                    return
                pos = parts.index(m["place"])
                if pos not in pending:
                    return
                pending.remove(pos)
                indices.add(n)
            if pending:
                todo.append((u, frozenset(pending)))
    if indices:
        return sorted(indices)


def payloads(b, i):
    """Each reaching tag carries its own set of required move paths."""
    e = b.events[i]
    p = e["place"]
    if e["glue_paths"] != [p]:
        return
    tags, via = set(), set()
    for item in selected_tags(b, e["at"], p):
        if not item:
            return
        table, active, moves = item
        variant = only(active)
        j = only(n for n in b.kind["Assignment"] if b.events[n]["variants"] is table)
        if j is None or not variant or variant["destructor"] or b.events[j]["input"] != p:
            return
        k = b.events[j]["at"][0]
        block = b.blocks[k]
        to = dict(block["switch"]).get(variant["tag"], block["otherwise"])
        test = decision(b, k, to)
        if (not test or test[0] != ("variant", variant["name"], k, to, j)
                or len({t["index"] for t in table}) != len(table)
                or len({t["tag"] for t in table}) != len(table)
                or any(not 0 <= field < variant["arity"] for field in variant["glue"])):
            return
        if b.v[p["local"]]["ty"] == "std::option::Option<std::string::String>":
            shape = [(t["index"], t["name"], t["arity"], t["glue"]) for t in table]
            if shape != [(0, "None", 0, []), (1, "Some", 1, [0])]:
                return
        paths = [dict(local=p["local"], projection=[{"downcast": variant["index"]}, {"field": f}])
                 for f in variant["glue"]]
        if (paths != variant["parts"] or not paths and not variant["empty"]
                or len(paths) != len(moves)
                or not all(moved(b, e, n) and b.events[n]["place"] in paths for n in moves)
                or any(sum(b.events[n]["place"] == part for n in moves) != 1 for part in paths)):
            return
        tags.add(variant["name"])
        via.update(test[1])
        via.update(moves)
    if tags:
        return tags, sorted(via)


def checked(b, i):
    e = b.events[i]
    p, at = e["place"], e["at"]
    l = p["local"]
    v = b.v[l]
    site = b.site(i)
    bb = b.blocks[at[0]]
    if (p["projection"] or not b.root(l) or not v["needs_drop"] or not v["user"] or v["guard_ref"]
            or e["replace"] or not e["drop_live"] or not e["tracked"] or not e["glue"]
            or not e["glue_paths"] or e["drop_origins"] != [] or b.rows[i]["lane"] != "normal"
            or not bb["real"] or bb["cleanup"] or bb["end"] != at or not e["normal"]
            or edges(b, at) != [tuple(e["normal"])] or b.blocks[e["normal"][0]]["cleanup"]
            or site["span"] != site["callsite"] or site["macros"] or site["lowering"] or b.source(i) != "}"
            or not e["arrivals"] or not b.raw["runtime_graph"] or contrary(b, i)):
        return
    if (list(b.peers(at, "RuntimeDrop")) or any(r["at"] == at and not r["cleanup"] for r in b.raw["runtime"])
            or any(r["at"] == at and not r["cleanup"] and r["op"] not in ("goto", "switch")
                   for r in b.raw["runtime_graph"])):
        return
    preds = {u[0] for u in b.pred[at[0], 0]}
    direct = [s["via"][0] for s in e["arrivals"] if len(s["via"]) == 2 and s["via"][-1] == at[0]]
    if sorted(preds) != sorted(direct):
        return
    origins = routes(b.d, b.raw).origins(at)
    if len(origins) != 1:
        return
    dep = only(origins)
    if dep:
        proof = departure(b, dep)
        if not proof:
            return
        via, cases = proof
    else:
        if (unoccupied(b.raw, e, b.events, b.defs) or not e["initialized"]
                or any(n != i and b.events[n]["place"] == p and written_row(b, n) == written_row(b, i)
                       for n in b.kind["DropSite"])):
            return
        via, cases = [], []
    whole = consumed(b, i)
    if whole:
        return set(), via + whole, dep, cases
    selected = payloads(b, i)
    if selected:
        tags, steps = selected
        return tags, list(dict.fromkeys(via + steps)), dep, cases


def words(b, i, name, tags, dep, steps):
    l = b.events[i]["place"]["local"]
    v = b.v[l]
    root = quote(name)
    string = (v["ty"] == "std::option::Option<std::string::String>" and "Some" in tags
              and all(erased(b.events[n]["type"]) == "std::string::String"
                      for n in steps if b.events[n]["k"] == "Move" and b.events[n]["place"]["local"] == l))
    if dep:
        if tags and not any(b.events[n]["k"] == "Move" and b.events[n]["place"]["local"] == l for n in steps):
            tag = only(tags)
            if tag:
                yield ("empty variant", quote("the " + tag + " variant of " + name + " has nothing left to drop."),
                       quote("nothing to drop in " + name + "’s " + tag + " variant."))
        if string:
            yield ("moved payload", [root + r" leaves scope\.", r"Any String was moved out\.", r"Nothing dropped\."],
                   [root + r" leaves scope\.", r"No String left to drop\."])
        return
    if string:
        yield ("moved String", [root + r" goes out of scope\.", r"Any String it held was moved out, so nothing is dropped\."],
               [root + r" leaves scope\.", r"No String left to drop\."])
    first = root + r" goes out of scope\."
    short = root + r" leaves scope\."
    if v["arg"]:
        first = "Parameter " + root + r" goes out of scope when the function returns\."
        short = root + r" goes out of scope on return\."
    yield ("variant moves" if tags else "complete move cut", [first, r"Nothing is left to drop\."],
           [short, r"Nothing dropped\."])


def receipt(b, i, tags, steps, dep, cases):
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
                or not on_site(b, i, m) or not binding(b, m.binding, l)
                or not (name := column(b, l, m)) or not (ctx := path_context(b, i, t, dep))
                or ctx[0] != name):
            continue
        for why, full, brief in words(b, i, name, tags, dep, steps):
            hit = t.match(full, brief, context=ctx[1])
            h = agreement(t, hit)
            if not dep:
                if h == "":
                    yield hit, why
                continue
            prefix = ("When ? returns early on L" if dep.residual else "On return at L") + str(dep.line) + ", when "
            if not h or not h.startswith(prefix) or not h.endswith(", "):
                continue
            terms = h[len(prefix):-2].split(" and ")
            if len(terms) == len(cases) and joint(b, cases, terms):
                yield hit, why + (" on ?" if dep.residual else " on return")


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (proof := checked(b, i)):
            continue
        match = only(receipt(b, i, *proof))
        if match:
            hit, why = match
            b.record([i], [hit], "drop with no destructor after " + why, via=proof[1])
