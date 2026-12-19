"""A Box::drop call and every retained field drop on separate dots.

These sites elaborate to a straight sequence of field destructions,
some guarded by a private boolean, and an unconditional Box destructor.
The pointer to the pointee is extracted in the first runtime block.
Require the entire sequence and match the receipts by projection.
"""
from rv3_contact import anchors, column, field_at, on_site, qualifier
from rv3_departures import routes
from rv3_destruction import covers, path_context, verify_retained
from rv3_inventory import postdominates
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import check_path, written_row


def sequence(b, e, graph, runs):
    """Read backwards from the Box destructor, checking every normal edge."""
    at = e["at"]
    inside = {k for k, block in graph.items() if block["at"] == at and not block["cleanup"]}
    last = only(k for k in inside if graph[k]["op"] == "box")
    if last is None or not postdominates(b.raw, at, last):
        return
    call = graph[last]["box"]
    if (not call or call["place"] != e["place"] or call["pointer"] or call["receiver"] < len(b.v)
            or call["borrow"][0] != last
            or call["method"] not in {"std::ops::Drop::drop", "core::ops::drop::Drop::drop"}):
        return

    def normal(k):
        return [j for j in graph[k]["targets"] if not graph[j]["cleanup"]]

    if len(normal(last)) != 1 or normal(last)[0] in inside:
        return
    seen = {last}
    next_block = last
    order = []
    while seen != inside:
        n = only(j for j in runs if b.events[j]["runtime"][0] not in seen
                 and normal(b.events[j]["runtime"][0]) == [next_block])
        if n is None:
            return
        run = b.events[n]
        k = run["runtime"][0]
        if k not in inside or graph[k]["op"] != "drop":
            return
        order.append(n)
        seen.add(k)
        if guard := run["guard"]:
            s = guard["switch"]
            if (s not in inside or s in seen or guard["off"] != next_block or guard["on"] != k
                    or set(normal(s)) != {k, next_block}):
                return
            seen.add(s)
            k = s
        next_block = k
    entries = inside & {0}
    for k, block in graph.items():
        if k not in inside:
            entries.update(inside.intersection(block["targets"]))
    if entries == {next_block} and set(order) == set(runs):
        return next_block, order[::-1]


def children(b, site):
    e = b.events[site]
    p = e["place"]
    l = p["local"]
    at = e["at"]
    block = b.blocks[at[0]]
    if (p["projection"] or not b.root(l) or not b.v[l]["ty"].startswith("std::boxed::Box<")
            or e["replace"] or not e["glue"] or not e["drop_live"] or not e["tracked"]
            or p not in e["initialized"] or p in e["absent"] or e["glue_paths"] != [p]
            or at != block["end"] or not block["targets"] or e["normal"] != block["targets"][0]
            or block["cleanup"] or not block["real"]
            or routes(b.d, b.raw).origins(at) != {None}):
        return
    runs = list(b.peers(at, "RuntimeDrop"))
    if not runs or any(b.rows[n]["rule"] or b.reasons[n] for n in runs):
        return
    graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"])
            or any(j not in graph for x in graph.values() for j in x["targets"])):
        return
    pieces = {}
    pointer = None
    for n in runs:
        run = b.events[n]
        k = run["runtime"][0]
        if (run["variant_gate"] or run["saved"] or not run["pointer"]
                or run["guard"] and run["guard"]["switch"] not in graph
                or not (step := only(run["pointer"]["path"])) or step["op"] != "Box"
                or step["input"] != dict(local=l, projection=[{"field": 0}, {"field": 0}])
                or step["at"][0] == k and step["at"][1] >= run["runtime"][1]
                or pointer is not None and step != pointer):
            return
        pointer = step
        place = verify_retained(b, e, run, graph)
        if not covers(p, place) or run["place"]["projection"] != place["projection"]:
            return
        path = place["projection"]
        if (len(path) != 2 or path[0] != "deref" or not isinstance(path[1], dict)
                or "field" not in path[1] or not (name := only(run["fields"]))):
            return
        index = path[1]["field"]
        if name.isdecimal() and name != str(index):
            return
        # A guarded child can be absent on some incoming histories.
        # No definitely absent child can appear in this list.
        if any(covers(a, place) and (a not in e["initialized"] or not run["guard"]) for a in e["absent"]):
            return
        pieces[n] = (index, name)
    chain = sequence(b, e, graph, runs)
    if not chain or pointer["at"][0] != chain[0]:
        return
    fields = [pieces[n] for n in chain[1]]
    if (fields == sorted(fields) and len({i for i, _ in fields}) == len(runs)
            and len({name for _, name in fields}) == len(runs)):
        return [(n, *pieces[n]) for n in chain[1]]


def child_mark(b, i, parent, label, path, n, index, name):
    l = b.events[i]["place"]["local"]
    members = b.d.members[parent.binding]
    if (index,) in members and field_at(members, (index,)) != name:
        return
    full = label + "." + name
    field = quote(full)
    if b.events[n]["guard"]:
        explain = "Rust checks a drop flag and drops " + field + r" only if it still holds a value\."
        brief = field + r" dropped if initialized\."
    else:
        explain = "[Tt]he value in " + field + r" is dropped here\."
        brief = field + r" dropped\."
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.end != m.line
                or m.binding != parent.binding or m.lane != parent.lane or not on_site(b, i, m)
                or column(b, l, m, field=True) != full):
            continue
        hit = t.match(explain, brief, context=qualifier(b, i))
        if agreement(t, hit) == path:
            return hit


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (parts := children(b, i)):
            continue
        p = b.events[i]["place"]
        for t, label in anchors(b, p["local"]):
            m = t.m
            ctx = path_context(b, i, t)
            if (m.endpoints != (m.handle, None) or m.end != m.line or not on_site(b, i, m)
                    or not ctx or ctx[0] != label):
                continue
            key = m.binding
            if (b.d.by_definition.get((b.body, key.start, key.stop)) != key
                    or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                                and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
                continue
            main = t.match("Rust runs the Box destructor for " + quote(label) + r" here\.",
                           "[Bb]ox destructor for " + quote(label) + r" runs\.", context=ctx[1])
            path = agreement(t, main)
            if path in (None, "On this path, "):
                continue
            if any(j != i and b.events[j]["place"] == p and written_row(b, j) == m.line
                   and check_path(b, j, m, path) for j in b.kind["DropSite"]):
                continue
            hits = [child_mark(b, i, m, label, path, *part) for part in parts]
            if all(hits):
                b.record([i, *(n for n, _, _ in parts)], [main, *hits],
                         "Box destructor and every retained field on separate dots")
                break
