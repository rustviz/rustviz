"""One remaining Box::drop after a whole or partial payload move.

The named destructor itself accounts for a DropSite. No inference of
deallocation, or of dropping the payload, from the fact it runs. In
particular a zero-sized payload need never have had a heap allocation.
"""
from rv3_contact import anchors, on_site
from rv3_departures import routes
from rv3_destruction import covers, path_context
from rv3_link_o_boxfields import sequence
from rv3_link_o_fallthrough import fixed_receiver
from rv3_link_o_options import fixed_input
from rv3_link_payloads import agreement
from rv3_observe import READS, WRITERS, only, quote
from rv3_overwrites import same_place
from rv3_paths import check_path, outcomes, written_row


def contrary(b, i):
    """Withhold a runtime claim on the leg opposite a fixed input."""
    for kind, value, k, _, _ in outcomes(b, b.events[i]["at"][0]):
        bb = b.blocks[k]
        p = bb.get("tested")
        if not p or kind not in {"bool", "variant"}:
            continue
        use = only(j for j in b.peers(bb["end"], READS, p) if b.events[j]["op"] == "SwitchInt")
        if use is None:
            continue
        if kind == "bool":
            fixed = fixed_input(b, use, p)
        else:
            j = b.definition(use)
            if j is None or b.events[j]["op"] != "Discriminant" or value not in ("Some", "None"):
                continue
            place = b.events[j]["input"]
            if not place:
                continue
            if value == "None" and fixed_receiver(b, j, place):
                return True
            fixed = fixed_input(b, j, place)
        if fixed and value != fixed[0]:
            return True
    return False


def allocation(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    at = e["at"]
    v = b.v[l]
    bb = b.blocks[at[0]]
    if (p["projection"] or not v["needs_drop"] or not v["ty"].startswith("std::boxed::Box<")
            or not b.root(l) or not e["glue"] or not e["tracked"] or not e["drop_live"]
            or p not in e["initialized"] or p in e["absent"] or e["glue_paths"] != [p]
            or not bb["real"] or bb["cleanup"] or at != bb["end"] or not e["normal"]
            or [x for x in bb["targets"] if not b.blocks[x[0]]["cleanup"]] != [e["normal"]]
            or next(b.peers(at, "RuntimeDrop"), None) is not None or e["drop_origins"]
            or b.site(i)["macros"] or b.site(i)["callsite"] != b.site(i)["span"]):
        return
    inside = dict(local=l, projection=["deref"])
    if not any(covers(inside, a) and a not in e["initialized"] for a in e["absent"]):
        return
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"])
            or any(j not in graph for x in graph.values() for j in x["targets"])
            or not sequence(b, e, graph, [])):
        return
    if e["replace"]:
        j = same_place(b, i)
        if j is None or b.site(j)["span"] != b.site(i)["span"]:
            return
        return [j]
    return []


def receipt(b, i, t, label, departure):
    e = b.events[i]
    p = e["place"]
    m = t.m
    ctx = path_context(b, i, t, departure)
    if (not ctx or ctx[0] != label or m.endpoints != (m.handle, None)
            or m.end != m.line or (m.line != departure.line if departure else not on_site(b, i, m))):
        return
    key = m.binding
    if (b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
        return
    name = quote(label)
    obj = "the old value in " + name if e["replace"] else name
    full = ["Rust runs the Box destructor for " + obj + (r"\." if e["replace"] else r" here\.")]
    brief = ["[Bb]ox destructor for " + obj + r" runs\."]
    inside = dict(local=p["local"], projection=["deref"])
    # At an ordinary close after a whole move the account is a pair.
    # The call alone cannot substitute for damage to the allocation
    # clause. Some paths repeat the same heading on both clauses.
    if not e["replace"] and not departure and inside in e["absent"]:
        if inside in e["initialized"]:
            return
        from rv3_box_layout import payload_size
        size = payload_size(b, p)
        if size is None:
            return
        if size in (0, "unknown"):
            full.append("The contents of " + name + r" aren’t dropped\.")
            brief.append("No drop of " + name + r"’s contents\.")
        else:
            full.append("Rust frees the Box allocation for " + name + r" without dropping its contents\.")
            brief.append("[Oo]nly the Box allocation for " + name + r" is freed\.")

    def attached(mark, words, start, size):
        if not ctx[1](mark, words, start, 1):
            return False
        if size == 1 or not words[start+1][0]:
            return True
        return words[start+1][0] == words[start][0] and ctx[1](mark, words, start+1, 1)

    claim = t.match(full, brief, context=attached)
    if claim and len(full) == 2 and t.words[0][claim[1][0]+1][0] != t.words[1][claim[2][0]+1][0]:
        return
    path = agreement(t, claim)
    if path is None or path == "On this path, " or departure and departure.residual and "?" not in path:
        return
    for j in b.kind["DropSite"]:
        if j == i or b.events[j]["place"] != p:
            continue
        if written_row(b, j) == m.line and check_path(b, j, m, path):
            return
        for other in routes(b.d, b.raw).origins(b.events[j]["at"]):
            if other and other.line == m.line and check_path(b, j, m, path, other):
                return
    return claim


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        via = allocation(b, i)
        e = b.events[i]
        if via is None or contrary(b, i):
            continue
        exits = routes(b.d, b.raw).origins(e["at"])
        if len(exits) != 1:
            continue
        leave, = exits
        rows = {}
        if leave:
            j = only(b.peers(leave.write, WRITERS, dict(local=0, projection=[])))
            if j is None or e["replace"] or leave.line == written_row(b, i):
                continue
            via.append(j)
            rows[leave.line] = "return destroying the Box"
        hit = only(h for t, name in anchors(b, e["place"]["local"])
                   if (h := receipt(b, i, t, name, leave)))
        if hit:
            b.record([i], [hit], "sole Box destructor before replacement" if e["replace"] else
                     "sole Box destructor after a payload move", via=via, rows=rows)
