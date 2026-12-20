"""The last owned member of a consumed closure.

The drop site is for the receiver, even when the runtime drop is just
one field. Recover the initial members from the creating body, account
for every move out of the receiver, and check every arrival before
matching the surviving member on its own explicitly scoped dot.
"""
from rv3_arguments import sole
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_departures import routes
from rv3_destruction import single_runtime, verify_retained
from rv3_link_capture_methods import placed, proof, resolve
from rv3_link_captured import construction
from rv3_link_o_innerloans import inner_ref, slot, source
from rv3_observe import LEND, READS, only
from rv3_paths import outcomes, written_row
from rv3_transfers import noncopy, using


def creator(b, built):
    a, i, ops = built
    op = a.events[i]
    x, z = a.site(i)["span"]
    h = only(r for r in b.d.hir["body"] if r[4] == b.body)
    head = b.raw["source"]
    entry = a.blocks[op["at"][0]]
    if (not h or not x == head["span"][0] < head["span"][1] <= h[0] < h[1] == z
            or head["macros"] or head["span"] != head["callsite"] or b.v[1]["source"] != a.site(i)
            or not entry["real"] or entry["cleanup"] or outcomes(a, op["at"][0])
            or op["successor"] is not None or a.site(i)["callsite"] != [x, z]
            or set(ops) != set(range(op["aggregate"]["arity"]))):
        return
    for index, j in ops.items():
        e = a.events[j]
        if (a.site(j) != a.site(i) or e["op"] != "Aggregate" or e["ordinal"] != index
                or e["at"] != op["at"] or e["k"] == "Move" and not e["move_out"]):
            return
    return h


def normal(b, i):
    """One real drop terminator and its unique retained call."""
    e = b.events[i]
    bb = b.blocks[e["at"][0]]
    n = only(b.peers(e["at"], "RuntimeDrop"))
    if (n is None or any(b.rows[j]["rule"] or b.reasons[j] or b.rows[j]["lane"] != "normal" for j in (i, n))
            or not e["normal"] or not e["glue"] or e["drop_origins"]
            or bb["end"] != e["at"] or not bb["real"] or bb["cleanup"] or not bb["checked"]
            or bb["checked_targets"] != bb["targets"] or edges(b, e["at"]) != [tuple(e["normal"])]
            or routes(b.d, b.raw).origins(e["at"]) != {None} or outcomes(b, e["at"][0])
            or b.site(n) != b.site(i) or b.site(i)["macros"] or b.site(i)["lowering"]
            or b.site(i)["callsite"] != b.site(i)["span"]):
        return
    run = b.events[n]
    graph = {node["bb"]: node for node in b.raw["runtime_graph"]}
    node = graph.get(run["runtime"][0])
    if (not node or len(graph) != len(b.raw["runtime_graph"]) or node["op"] != "drop"
            or node["flag"] or node["dispatch"] or node["box"] or run["variant_gate"] or run["saved"]
            or any(t not in graph for t in node["targets"])
            or only(t for t in node["targets"] if not graph[t]["cleanup"]) is None
            or run["guard"] and run["guard"]["switch"] not in graph
            or verify_retained(b, e, run, graph) != (e["place"] if run["pointer"] else run["place"])):
        return
    return n


def exit_drop(b, i, h):
    e = b.events[i]
    q = e["place"]
    v = b.v[1]
    if (q != dict(local=1, projection=[]) or v["ref"] or not v["needs_drop"] or v["copy_type"]
            or not e["tracked"] or not e["drop_live"] or e["replace"] or b.defs[1] or not e["arrivals"]
            or e["glue_paths"] != [q] or q not in e["initialized"] or q in e["absent"]
            or b.site(i)["span"] != [h[1] - 1, h[1]] or written_row(b, i) != h[3]):
        return
    n = normal(b, i)
    if n is not None and not b.events[n]["pointer"] and b.events[n]["place"]["local"] == 1:
        return n


def consumed(b, f, k):
    """Follow the moved environment member to a single owned argument."""
    e = b.events[k]
    w = only(b.peers(e["at"], "Assignment"))
    if (w is None or using(b, w) != k or not noncopy(e) or e["fields"] != [None] or e["place"] != f.place
            or e["type"] != f.ty or b.events[w]["type"] != f.ty or b.site(k) != b.site(w)
            or b.site(k)["macros"] or b.site(k)["callsite"] != b.site(k)["span"]
            or not resolved_use(f.parent, f.binding.local, b.site(k)["span"], True)):
        return
    m = sole(b, w)
    c = call(b, m) if m is not None else None
    if (not c or b.definition(m) != w or not noncopy(b.events[m]) or b.events[m]["type"] != f.ty
            or b.events[m]["place"] != b.events[w]["place"] or c.args != {1: m}
            or not c.argument(0) or list(c.argument(0)[:2]) != b.site(k)["span"]
            or c.block["arguments"][0] != b.site(k) or not c.block["checked"] or c.block["cleanup"]
            or not c.block["real"] or b.events[c.result]["successor"] not in c.block["checked_targets"]):
        return
    return [w, k, m, c.result]


def exact(b, f, t, ids, label):
    m = t.m
    return (m.hit and not m.lane and not b.d.stroke_lanes.get(m.id) and placed(b, t, f, ids)
            and all(on_site(b, j, m) for j in ids)
            and f.binding in b.d.declared[m.handle] and b.d.columns.get(m.handle) == m.column == label
            and column(f.parent, f.binding.local, m, field=True) == label)


def receipt(b, built, ids, k, whole):
    data = slot(b, built, k)
    if not data:
        return
    f, part = data
    a = f.parent
    src = source(b, k, f, part)
    w = inner_ref(b, k, f)
    if (not src or f.by_ref or f.through or not noncopy(a.events[f.operand]) or w is None
            or b.events[k]["kind"] != "Shared" or b.events[k]["loan"] is None):
        return
    label, use, root = src
    via = [k, w]
    earlier = None
    if part:
        result = resolve(b, k, built)
        if not result or not whole:
            return
        other, member, c, group, behind = result
        if (member != part or other.binding != f.binding or behind or other.place != f.place
                or c.block["callee"] != f.ty + "::len" or c.function != "len"
                or b.events[c.result]["successor"] != [b.events[ids[0]]["at"][0], 0]):
            return
        earlier = only(proof(b, k, *result))
        if not earlier or earlier[1:] != ([0, 2], [0, 2]):
            return
        via = [*group, c.result]
    if whole:
        words = (f"Rust drops the captured {label} as part of the closure.",
                 f"the captured {label} dropped with the closure.")
    else:
        words = (f"Rust drops the captured {label} here.", f"the captured {label} dropped.")
    start = 2 if earlier else 0
    for t in a.participants[f.binding.local]:
        m = t.m
        if not exact(b, f, t, ids, label):
            continue
        if earlier:
            if earlier[0] != t.target or tuple(b.site(k)["span"]) not in b.d.tokens[m.handle]:
                continue
        elif m.handle != root or use[:2] not in b.d.tokens[m.handle]:
            continue
        if all(seq[start:] == [("Inside the closure, ", text)] for seq, text in zip(t.words, words, strict=True)):
            yield f, (t.target, [0, start + 1], [0, start + 1]), via


def straight(b, e):
    """Follow unique normal edges to the exit. Rustc's states must
    cover all nonempty incoming paths, including every suffix.
    """
    bb = e["at"][0]
    trail = [bb]
    suffixes = set()
    while bb:
        incoming = only(b.pred.get((bb, 0), ()))
        if not incoming or incoming[0] in trail:
            return False
        pred = b.blocks[incoming[0]]
        if (tuple(pred["end"]) != incoming or not pred["real"] or pred["cleanup"] or not pred["checked"]
                or pred["targets"] != pred["checked_targets"] or edges(b, pred["end"]) != [(bb, 0)]):
            return False
        bb = incoming[0]
        trail.append(bb)
        suffixes.add(tuple(reversed(trail)))
    return (not b.pred.get((0, 0)) and len(suffixes) == len(e["arrivals"])
            and suffixes == {tuple(state["via"]) for state in e["arrivals"]})


def retained(b, built, i, n):
    e, r = b.events[i], b.events[n]
    fields = b.v[1].get("drop_fields")
    if (r["guard"] or e["initialized"] != [e["place"]] or not fields
            or not straight(b, e) or len(fields) != len(set(fields)) or not set(fields) <= set(built[2])):
        return
    via = []
    a, _, ops = built
    lost = []
    live = []
    for field, op in ops.items():
        p = dict(local=1, projection=[dict(field=field)])
        reads = [j for j in b.users[1] if b.events[j]["k"] in READS | LEND and b.events[j]["place"] == p]
        k = only(reads)
        if k is None or outcomes(b, b.events[k]["at"][0]):
            return
        if field not in fields:
            if (a.events[op]["k"] != "Copy" or not a.events[op]["copy_type"] or a.events[op]["move_out"]
                    or b.events[k]["k"] != "Borrow" or not (data := slot(b, built, k)) or data[1]
                    or not source(b, k, *data) or (w := inner_ref(b, k, data[0])) is None):
                return
            via += [k, w]
        elif b.events[k]["k"] == "Move":
            data = slot(b, built, k)
            if (not data or data[1] or data[0].by_ref or not noncopy(a.events[op])
                    or not (sent := consumed(b, data[0], k))):
                return
            via += sent
            lost.append(p)
        else:
            if b.events[k]["k"] != "Borrow":
                return
            live.append(k)
    k = only(live)
    if (k is None or len(ops) != sum(b.events[j]["k"] in READS | LEND for j in b.users[1])
            or e["absent"] != lost or not lost and not a.events[ops[fields[0]]]["place"]["projection"]):
        return
    for state in e["arrivals"]:
        parts = state["parts"]
        if (not state["via"] or state["via"][-1] != e["at"][0] or not state["any"] or not state["root"]
                or state["absent"] or state["whole"] == bool(lost) or len(parts) != len(lost)
                or any(not only(u for u in parts if u["place"] == p and u["absent"] and not u["init"]) for p in lost)):
            return
    result = only(receipt(b, built, [i, n], k, not lost))
    if not result:
        return
    f, hit, extra = result
    if lost:
        if r["place"] != f.place or r["fields"] != [None] or r["type"] != f.ty:
            return
    elif single_runtime(b, i) != n or r["fields"] or r["type"] != b.v[1]["ty"]:
        return
    return f, hit, [*via, *extra]


def run(b):
    if b.raw["kind"] != "Closure" or b.v[1]["ref"] or not b.kind["DropSite"]:
        return
    built = construction(b)
    if not built or not (h := creator(b, built)):
        return
    for i in b.kind["DropSite"]:
        n = exit_drop(b, i, h)
        if n is not None and (result := retained(b, built, i, n)):
            f, hit, via = result
            b.record([i, n], [hit], "last intact member of the consumed closure", capture=f.binding, via=via)
