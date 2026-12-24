"""A missing payload is compatible with a surviving Box destructor.

In elaborated MIR the compiler either retains Drop(box) or explicitly
borrows the owner before invoking Drop::drop. Check every path from entry
into the lowering of this drop to its normal continuation.
"""

import copy
from evidence import prefix, simple

title = "Box destructor"


def certain(b, site, p):
    at = site["at"]
    if p not in site["initialized"] or p not in site["glue_paths"]:
        return
    if any(prefix(a, p) for a in site["absent"]):
        return
    inner = dict(p, projection=p["projection"] + ["deref"])
    if not any(prefix(inner, q) for q in site["absent"]):
        return
    nodes = {i["bb"]: i for i in b.raw["runtime_graph"] if not i["cleanup"]}
    here = {k for k, i in nodes.items() if i["at"] == at}
    if not here:
        return
    # Roots include those with both internal and external predecessors.
    entries = here - {t for k in here for t in nodes[k]["targets"]}
    entries.update(
        t for k, i in nodes.items() if k not in here for t in i["targets"] if t in here
    )
    if 0 in here:
        entries.add(0)
    if not entries:
        return
    explicit = {
        k
        for k in here
        if (bx := nodes[k].get("box"))
        and nodes[k]["op"] == "box"
        and bx["place"] == p
        and bx["borrow"][0] == k
        and bx["method"] == "std::ops::Drop::drop"
    }
    retained = {
        e["runtime"][0]
        for e in b.raw["runtime"]
        if not e["cleanup"]
        and e["at"] == at
        and e["place"] == p
        and simple(e["type"]).startswith("Box<")
        and e["glue"]
        and e["runtime"][0] in here
        and nodes[e["runtime"][0]]["op"] == "drop"
    }
    hits = explicit | retained
    if not hits:
        return
    # Prove the property backwards, with no assumption at a cycle,
    # a normal exit, or a successor outside this drop's expansion.
    proved = set(hits)
    while True:
        prior = len(proved)
        for k in here - proved:
            succ = set(nodes[k]["targets"]) & nodes.keys()
            if succ and succ <= proved:
                proved.add(k)
        if prior == len(proved):
            break
    if entries <= proved:
        return dict(
            at=at, entry=sorted(entries), explicit=sorted(explicit), retained=sorted(retained)
        )


def prove(x):
    if (
        x.tag != "ItsDropped"
        or x.why != "part"
        or x.value != {"noun": "Box"}
        or x.when
        or not isinstance(x.start, dict)
        or "Column" not in x.start
    ):
        return
    c = x.start["Column"]
    b = x.b
    if c["body"] != b.id or len(c["places"]) != 1:
        return
    p = c["places"][0]
    v = b.variable(p)
    if not v or not v["needs_drop"]:
        return
    if not p["projection"] and not simple(v["ty"]).startswith("Box<"):
        return
    sites = [
        e
        for e in b.events
        if e["k"] == "DropSite"
        and b.active(e["at"])
        and prefix(e["place"], p)
        and b.line(e["at"]) == x.row
    ]
    if not sites:
        return
    evidence = []
    for site in sites:
        if site["replace"]:
            return
        proof = certain(b, site, p)
        if not proof:
            return
        evidence.append(proof)
    return dict(body=b.id, owner=p, sites=evidence)


def plant(x, proof):
    yield "moved payload stated instead", x.with_value(noun="String")
    yield "wrong row", x.shift()
    c = x.start["Column"]
    p = proof["owner"]
    payload = dict(p, projection=p["projection"] + ["deref"])
    yield "pointee as receiver", x.change(start=dict(Column=dict(c, places=[payload])))
    b = x.b
    no_calls = copy.copy(b)
    no_calls.raw = dict(
        b.raw, runtime=[], runtime_graph=[dict(i, box=None) for i in b.raw["runtime_graph"]]
    )
    yield "no destructor", x.change(b=no_calls)
    # Even a real destructor at the correct exit is insufficient if
    # a new normal path from that exit can bypass it.
    branch = copy.copy(b)
    graph = list(b.raw["runtime_graph"])
    fresh = max(i["bb"] for i in graph) + 1
    site = proof["sites"][0]
    graph.append(
        dict(
            bb=fresh,
            at=site["at"],
            op="switch",
            cleanup=False,
            box=None,
            targets=[site["entry"][0], fresh + 1],
        )
    )
    graph.append(dict(bb=fresh + 1, at=None, op="other", cleanup=False, box=None, targets=[]))
    branch.raw = dict(b.raw, runtime_graph=graph)
    yield "normal path around drop", x.change(b=branch)
