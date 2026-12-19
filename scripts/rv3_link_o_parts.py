"""Read the exact surviving array range or the full list of retained fields.

Follow every ordinary destructor edge at the site. A generic 'remaining
fields' sentence needs an explicit account of the missing field and the
move that removed it. A named list must agree with the runtime order.
"""
import re

from rv3_boundaries import edges
from rv3_contact import column, field_at, on_site
from rv3_departures import routes
from rv3_destruction import path_context, verify_retained
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_replaced import writer
from rv3_link_o_returnflags import departure
from rv3_link_payloads import agreement
from rv3_observe import LEND, WRITERS, only, quote
from rv3_paths import outcomes, written_row


def chain(b, i):
    e = b.events[i]
    p, at = e["place"], e["at"]
    l = p["local"]
    bb = b.blocks[at[0]]
    site = b.site(i)
    if (p["projection"] or not b.root(l) or not b.v[l]["user"] or b.v[l]["guard_ref"]
            or not b.v[l]["needs_drop"] or not e["glue"] or not e["tracked"] or not e["drop_live"]
            or not e["glue_paths"] or b.rows[i]["lane"] != "normal"
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or not e["replace"] and b.source(i) != "}"
            or not e["normal"] or not bb["real"] or bb["cleanup"] or bb["end"] != at
            or p not in e["initialized"] or p in e["absent"] or edges(b, at) != [tuple(e["normal"])]):
        return
    runs = list(b.peers(at, "RuntimeDrop"))
    if (not runs or any(b.rows[j]["rule"] or b.reasons[j] or not b.events[j]["place"]["projection"]
                        for j in runs) or contrary(b, i)):
        return
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if len(graph) != len(b.raw["runtime_graph"]) or 0 not in graph:
        return
    inside = {k for k, r in graph.items() if r["at"] == at and not r["cleanup"]}
    by_block = {}
    for j in runs:
        r = b.events[j]
        k = r["runtime"][0]
        if (r["guard"] or r["pointer"] or r["saved"] or r["variant_gate"] or k not in inside
                or graph[k]["flag"] or graph[k]["box"] or graph[k]["dispatch"]
                or k in by_block or r["place"]["local"] != l
                or verify_retained(b, e, r, graph) != r["place"]):
            return
        by_block[k] = j
    if by_block.keys() != inside:
        return
    enter = {k for src, row in graph.items() if src not in inside and not row["cleanup"]
             for k in row["targets"] if k in inside}
    k = only(enter | (inside & {0}))
    order = []
    while k in inside:
        if by_block[k] in order or any(v not in graph for v in graph[k]["targets"]):
            return
        order.append(by_block[k])
        k = only(v for v in graph[k]["targets"] if not graph[v]["cleanup"])
        if k is None:
            return
    if set(order) == set(runs):
        return order


def array(b, i, runs, name):
    """A subslice uses an exclusive upper bound in the array case."""
    j = only(runs)
    if j is None:
        return
    r = b.events[j]
    step = only(r["place"]["projection"])
    if not step or "subslice" not in step or r["fields"]:
        return
    sub = step["subslice"]
    start, stop = sub["from"], sub["to"]
    l = r["place"]["local"]
    ty = re.fullmatch(r"\[(.+); (\d+)\]", b.v[l]["ty"])
    if (not ty or sub["from_end"] or not 0 <= start < stop <= int(ty[2])
            or r["type"] != "[" + ty[1] + "; " + str(stop - start) + "]"
            or stop - start >= int(ty[2])):
        return
    e = b.events[i]
    for missing in e["absent"]:
        if missing in e["initialized"]:
            continue
        path = missing["projection"]
        if not path or "constant_index" not in path[0]:
            return
        index = path[0]["constant_index"]
        if (index["min_length"] != int(ty[2]) or index["from_end"]
                or not 0 <= index["offset"] < int(ty[2]) or start <= index["offset"] < stop):
            return
    slot = str(start) if stop == start + 1 else str(start) + ".." + str(stop)
    return name + "[" + slot + "]"


def fields(b, i, runs, m):
    """Require MIR and HIR names at each index, including tuple numbers."""
    e = b.events[i]
    l = e["place"]["local"]
    size = b.v[l].get("product_fields")
    if not size:
        return
    result = {}
    members = b.d.members[m.binding]
    for j in runs:
        r = b.events[j]
        step = only(r["place"]["projection"])
        if not step or "field" not in step:
            return
        k = step["field"]
        field = field_at(members, (k,))
        if (not field or r["fields"] != [field] or not 0 <= k < size or k in result
                or field.isdecimal() and field != str(k)
                or any(p not in e["initialized"] and p["projection"][:1] == [step] for p in e["absent"])):
            return
        result[k] = m.column + "." + field
    if list(result) == sorted(result) and len(set(result.values())) == len(runs):
        return result


def omitted(b, i, parts, m):
    """Reconstruct the precise complement even in a self-update."""
    e = b.events[i]
    l = e["place"]["local"]
    k = only(set(range(b.v[l]["product_fields"])) - set(parts))
    if k is None:
        return
    missing = dict(local=l, projection=[dict(field=k)])
    name = field_at(b.d.members[m.binding], (k,))
    if (not name or name.isdecimal() and name != str(k)
            or m.column + "." + name in parts.values()
            or missing not in e["absent"] or missing in e["initialized"]
            or any(p != missing for p in e["absent"] if p not in e["initialized"])):
        return

    def sibling(j):
        op = b.events[j]
        path = op["place"]["projection"]
        if op["k"] in WRITERS | LEND | {"Move", "ScopeEnd", "DropSite"}:
            return bool(path and "field" in path[0] and path[0]["field"] in parts)
        return True

    move = only(j for j in b.users[l] if b.events[j]["k"] == "Move" and b.events[j]["place"] == missing
                and b.events[j]["move_out"] and not b.events[j]["copy_type"] and b.events[j]["fields"] == [name]
                and b._reaches(j, i, sibling=sibling))
    if move is not None:
        return m.column + "." + name, move


def wording(b, i, runs, t, label):
    element = array(b, i, runs, label)
    if element:
        line = quote("Rust drops " + element + ".")
        yield line, line, "retained array range", []
        return
    parts = fields(b, i, runs, t.m)
    if not parts:
        return
    if len(parts) <= 2:
        line = quote("Rust drops " + " and ".join(parts.values()) + ".")
        yield line, line, "listed retained fields", []
    moved = omitted(b, i, parts, t.m)
    if moved:
        gone = quote(moved[0] + " was moved out.")
        full = "[Tt]he remaining fields of " + quote(label + " are dropped.")
        short = quote("Remaining fields of " + label + " dropped.")
        yield [full, gone], [gone, short], "remaining fields after a move", [moved[1]]


def receipt(b, i, runs, dep):
    e = b.events[i]
    l = e["place"]["local"]
    row = dep.line if dep else written_row(b, i)
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != row or m.end != row or m.endpoints != (m.handle, None)
                or not binding(b, m.binding, l) or not (label := column(b, l, m))
                or dep and not m.lane
                or not (path := path_context(b, i, t, dep)) or label != path[0]
                or not dep and not on_site(b, i, m)
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane):
            continue
        for full, short, mode, proof in wording(b, i, runs, t, label):
            hit = t.match(full, short, context=path[1])
            head = agreement(t, hit)
            if head in (None, "On this path, ") or dep and not head:
                continue
            if any(j != i and b.events[j]["k"] == "DropSite" and b.events[j]["place"] == e["place"]
                   and written_row(b, j) == row and (not head or not set(outcomes(b, e["at"][0])).difference(
                       outcomes(b, b.events[j]["at"][0]))) for j in b.users[l]):
                continue
            yield hit, mode, proof


def run(b):
    if not b.kind["RuntimeDrop"]:
        return
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (runs := chain(b, i)):
            continue
        e = b.events[i]
        via = []
        if e["replace"]:
            a = writer(b, i)
            if a is None:
                continue
            via.append(a)
        deps = routes(b.d, b.raw).origins(e["at"])
        if len(deps) != 1:
            continue
        dep, = deps
        if dep:
            proof = departure(b, dep)
            if not proof or e["replace"]:
                continue
            via.extend(proof[0])
        result = only(receipt(b, i, runs, dep))
        if result:
            hit, mode, proof = result
            rows = {dep.line: "destruction on return"} if dep else {}
            b.record([i, *runs], [hit], mode, via=[*via, *proof], rows=rows)
