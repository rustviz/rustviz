"""The two fields of a temporary result have complementary fates.

Check the returned struct in the callee, the projected move in this
body, and the sole retained destructor of the other field. Only then
can 'remaining initialized fields' identify that exact runtime call.
"""
from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_departures import routes
from rv3_destruction import path_context, verify_retained
from rv3_link_o_boxonly import contrary
from rv3_link_payloads import agreement
from rv3_literals import location
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy


def fields(b, c, ty):
    """Match the complete output place of this call, including both operands."""
    callee = only(body for body in b.d.bodies.values() if body["name"] == c.block["callee"])
    if not callee:
        return
    store = only(e for e in callee["events"] if e["k"] in {"Assignment", "CallResult"}
                 and e["place"] == dict(local=0, projection=[]))
    if (not store or store["op"] != "Aggregate" or not (shape := store["aggregate"])
            or erased(store["type"]) != ty or not store["repr"]["glue"] or shape["kind"] != "struct"
            or shape["destructor"] or shape["arity"] != 2 or shape["constants"]
            or shape["adt"] != ty.partition("<")[0].split("::")[-1]
            or len(shape["fields"]) != 2 or len(set(shape["fields"])) != 2):
        return
    reads = [x for x in callee["events"] if x["at"] == store["at"] and x["k"] in READS]
    if (len(reads) == 2 and {x["ordinal"] for x in reads} == {0, 1}
            and all(noncopy(x) and x["op"] == "Aggregate" and x["repr"]["glue"] for x in reads)):
        reads.sort(key=lambda x: x["ordinal"])
        return [(shape["fields"][j], erased(x["type"])) for j, x in enumerate(reads)]


def pair(b, i):
    e = b.events[i]
    root, at = e["place"], e["at"]
    l = root["local"]
    v = b.v[l]
    bb = b.blocks[at[0]]
    missing = only(e["absent"])
    if (root["projection"] or not b.scratch(l) or v.get("product_fields") != 2 or not v["needs_drop"]
            or not e["tracked"] or not e["glue"] or not e["drop_live"] or e["replace"]
            or e["initialized"] != [root] or not missing or e["glue_paths"] != [root, missing]
            or not bb["real"] or bb["cleanup"] or at != bb["end"] or not e["normal"]
            or b.rows[i]["lane"] != "normal" or edges(b, at) != [tuple(e["normal"])]
            or routes(b.d, b.raw).origins(at) != {None} or contrary(b, i)):
        return
    j = only(b.defs[l])
    m = only(h for h in b.users[l] if b.events[h]["k"] == "Move")
    n = only(b.peers(at, "RuntimeDrop"))
    if (j is None or m is None or n is None or b.events[j]["k"] != "CallResult"
            or not b.reaches(j, m) or not b.reaches(m, i)
            or any(b.site(h)["macros"] or b.site(h)["span"] != b.site(h)["callsite"] for h in (i, j, m))):
        return
    maker, moved, run = b.events[j], b.events[m], b.events[n]
    c = call(b, j)
    if (not c or not c.written or c.written[-1] != "call" or c.target() != c.function
            or c.block.get("call_source") != "Normal" or c.result != j or maker["place"] != root
            or v["source"] != c.site or c.site["span"] != list(c.written[:2])
            or erased(maker["type"]) != v["ty"] or not maker["repr"]["glue"]
            or not (parts := fields(b, c, v["ty"])) or not noncopy(moved) or not moved["repr"]["glue"]
            or moved["place"] != missing or missing["local"] != l
            or missing["projection"] not in ([dict(field=0)], [dict(field=1)])):
        return
    pos = missing["projection"][0]["field"]
    name, ty = parts[pos]
    kept, other = parts[1 - pos]
    if (moved["fields"] != [name] or erased(moved["type"]) != ty or not e["arrivals"]
            or not all(a["root"] and a["any"] and not a["absent"] and not a["whole"]
                       and a["parts"] == [dict(place=missing, init=False, absent=True)] for a in e["arrivals"])):
        return
    via = [j, m]
    if moved["op"] == "Aggregate":
        w = only(b.peers(moved["at"], "Assignment"))
        if w is None:
            return
        update = b.events[w]
        shape = update.get("aggregate")
        if (not shape or shape["kind"] != "struct" or shape["fields"] != [x[0] for x in parts]
                or erased(update["type"]) != v["ty"] or not (args := inputs(b, w)) or args.get(pos) != m
                or not b.site(m)["span"][0] < c.written[0] < c.written[1] < b.site(m)["span"][1]):
            return
        via.append(w)
    elif moved["op"] != "Use" or moved["ordinal"] != 0:
        return
    graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
    k = run["runtime"][0]
    if (len(graph) != len(b.raw["runtime_graph"]) or any(t not in graph for x in graph.values() for t in x["targets"])
            or {x for x, block in graph.items() if block["at"] == at and not block["cleanup"]} != {k}
            or only(h for h in graph[k]["targets"] if h != k and not graph[h]["cleanup"]) is None
            or k in graph[k]["targets"] or graph[k]["box"] or graph[k]["flag"] or graph[k]["dispatch"]
            or run["saved"] or run["pointer"] or run["guard"] or run["variant_gate"]
            or run["place"] != dict(local=l, projection=[dict(field=1 - pos)])
            or run["fields"] != [kept] or erased(run["type"]) != other
            or verify_retained(b, e, run, graph) != run["place"]):
        return
    return n, l, c, m, name, via


def branch(b, i, mark):
    """A drop on either leg of one if-let can use the closing row of the then block."""
    if not mark.lane:
        return on_site(b, i, mark)
    group, _, side = mark.lane.partition(".")
    yes = b.d.legs.get((b.owner, group + ".0"))
    no = b.d.legs.get((b.owner, group + ".1"))
    case = only(outcomes(b, b.events[i]["at"][0]))
    if (not yes or not no or yes[-1] != "if" or no[-1] != "else" or yes[4:12] != no[4:12]
            or not case or case[0] != "variant" or yes[3] != mark.line or no[2] != mark.line
            or b.site(i)["span"] != [yes[1] - 1, yes[1]] or yes[4:8] not in b.d.hir["if"]):
        return False
    _, tag, switch, target, event = case
    block = b.blocks[switch]
    disc = b.events[event]
    test = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[:2] == yes[8:10]
                and h[10:12] == tuple(b.site(event)["span"]))
    return (test and disc.get("op") == "Discriminant" and disc["place"] == block.get("tested")
            and side in {"0", "1"} and tag == ("Some" if side == "0" else "None")
            and (block.get("otherwise") == target) == (side == "1"))


def receipts(b, i, l, c, move, name):
    part = "field " + name + " of "
    result = part + c.target() + "’s result"
    if b.events[move]["op"] == "Aggregate":
        words = "[Mm]" + quote("ove from " + result + ".")
    else:
        words = ["[Ff]" + quote(result[1:] + " moved out."), quote("You can’t use the whole temporary.")]
    desc = part + "this temporary"
    full = quote(f"Rust skips {desc} and drops the remaining initialized fields.")
    short = "[Ii]" + quote(f"nitialized fields dropped, skipping {desc}.")
    for t in b.participants[l]:
        m = t.m
        if (not location(b, t, l) or m.endpoints != (m.handle, None) or not on_site(b, move, m)
                or (m.binding.start, m.binding.stop, m.binding.line) != c.written[:3]):
            continue
        moved = t.match(words, words, context=qualifier(b, move))
        if agreement(t, moved) in (None, "On this path, "):
            continue
        for u in b.participants[l]:
            mark = u.m
            if (not location(b, u, l) or mark.binding != m.binding or mark.handle != m.handle
                    or mark.line != written_row(b, i) or mark.endpoints != m.endpoints
                    or b.d.stroke_lanes.get(mark.id, mark.lane) != mark.lane
                    or not (ctx := path_context(b, i, u)) or ctx[0] != "this temporary"):
                continue
            hit = u.match(full, short, context=ctx[1])
            head = agreement(u, hit)
            if head in (None, "On this path, ") or not branch(b, i, mark):
                continue
            if not any(h != i and b.events[h]["k"] == "DropSite" and written_row(b, h) == mark.line
                       and check_path(b, h, mark, head) for h in b.users[l]):
                yield hit, moved


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (info := pair(b, i)):
            continue
        n, l, c, move, name, via = info
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        hits = only(receipts(b, i, l, c, move, name))
        if hits:
            b.record([i, n], list(hits), "sole sibling after moving a temporary field", via=via)
