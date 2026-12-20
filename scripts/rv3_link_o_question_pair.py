"""Two residuals and a conditional replacement on the same source line.

The old slot may or may not be full, both just before reassignment and
if the first operation fails. If only the second fails, the replacement
is intact. Require all three captions on the same resolved dot.
"""
import re

from rv3_arguments import sole
from rv3_drop_operands import checked_residual, complete, direct_use, visible_slot, whole_runtime
from rv3_link_try import read_into
from rv3_transfers import noncopy, using
from rv3_contact import anchors
from rv3_departures import routes
from rv3_destruction import path_context
from rv3_link_o_normal import retained
from rv3_link_o_returnflags import departure, flagged, states
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_question_paths import decode, spelling


def follows(b, start, stop, imaginary=None):
    """Straight, checked, normal path. Break may carry a false edge to Continue."""
    seen = set()
    k = start
    while k not in seen:
        seen.add(k)
        x = b.blocks[k]
        aims = x["targets"]
        if (not x["real"] or x["cleanup"] or not x["checked"] or not aims
                or x["end"][0] != k or x.get("invalid")
                or (x["checked_targets"] != aims and
                    (k != start or imaginary is None or x["checked_targets"] != aims + [[imaginary, 0]]))):
            return
        edges = [a for a in aims if not b.blocks[a[0]]["cleanup"]]
        if len(edges) != 1 or edges[0][1]:
            return
        if k == stop:
            return seen
        k = edges[0][0]


def residual(b, dep, site, count):
    trail = departure(b, dep)
    if not trail or len(trail[1]) != count:
        return
    via, cases = trail
    last = checked_residual(b, dep, trail)
    if not last:
        return
    k = b.events[last.call]["at"][0]
    s = b.blocks[last.split]
    arms = dict(s["switch"])
    ok, bad, invalid = arms["0"], arms["1"], s["otherwise"]
    if (not follows(b, k, k) or [last.split, 0] not in b.blocks[k]["targets"]
            or not s["checked"] or not s["real"] or s["cleanup"]
            or s["targets"] != s["checked_targets"] or s["invalid"] != [invalid]
            or len({ok, bad, invalid}) != 3 or s["targets"] != [[ok, 0], [bad, 0], [invalid, 0]]
            or last.leg != bad or not follows(b, bad, dep.write[0], ok)
            or not follows(b, dep.write[0], site)):
        return
    return last, via, cases


def citations(t, name, operand):
    conditional = (rf"Rust checks a drop flag and drops {name} only if it still holds a value\.",
                   rf"{name} dropped if initialized\.")
    final = (rf"{name}’s (?:resource|value) is dropped when the function returns\.",
             rf"{name} dropped on return\.")
    heads = [f"When {operand} succeeds, ", f"When {operand} fails, ",
             "When one ? succeeds and the next fails, "]
    hits = []
    for style, words in enumerate(t.words):
        matches = [(j, prefix, bool(re.fullmatch(final[style], text)))
                   for j, (prefix, text) in enumerate(words)
                   if re.fullmatch(conditional[style], text) or re.fullmatch(final[style], text)]
        if [(h, whole) for j, h, whole in matches] != list(zip(heads, [False, False, True])):
            return
        hits.append([j for j, _, _ in matches])
    return [(t.target, [j, 1], [k, 1]) for j, k in zip(*hits, strict=True)]


def replacement(b, drop, assign, first, second):
    """The value prepared before the flag check must be distinct
    from the old slot. Check both moves and the exact destination.
    """
    q = b.events[drop]
    p = q["place"]
    write = using(b, assign)
    if (write is None or not read_into(b, assign, write) or not noncopy(b.events[write])
            or not direct_use(b, p["local"], b.site(assign))):
        return
    maker = b.definition(write)
    if (maker is None or sole(b, maker) != write
            or not b.scratch(b.events[write]["place"]["local"])):
        return
    take = using(b, maker)
    if take is None or not read_into(b, maker, take):
        return
    source = b.events[take]
    local = source["place"]["local"]
    if (not noncopy(source) or source["fields"] or source["place"]["projection"]
            or local == p["local"] or not direct_use(b, local, b.site(take))
            or source["at"][0] != q["at"][0] or source["at"][1] >= q["at"][1]):
        return
    path = follows(b, q["normal"][0], b.events[second.call]["at"][0])
    if not path:
        return
    path.update([b.events[first.call]["at"][0], first.split, q["at"][0], second.split])
    if any(e["place"]["local"] == p["local"] and e["at"][0] in path
           and i not in (drop, assign) and e["k"] != "RuntimeDrop" for i, e in enumerate(b.events)):
        return
    return take, maker, write, assign


def pair(b, rt, graph, i, n, arrivals):
    e = b.events[i]
    p = e["place"]
    a, = [d for d in arrivals if arrivals[d] == "mixed"]
    z, = [d for d in arrivals if arrivals[d] == "intact"]
    if (not a.residual or not z.residual or a.line != z.line or a.span == z.span
            or sorted(h[:2] for h in b.d.hir["question"] if h[4] == b.owner and h[2] == a.line)
            != [a.span, z.span]):
        return
    x = residual(b, a, e["at"][0], 1)
    y = residual(b, z, e["at"][0], 2)
    if not x or not y:
        return
    first, second = x[0], y[0]
    ok = decode(b, y[2][0])
    if (not ok or not ok.success or ok.call != first.call or ok.split != first.split
            or ok.span != a.span or ok.leg == first.leg or ok.call == second.call):
        return
    j = only(j for j in b.users[p["local"]] if b.events[j]["k"] == "DropSite"
             and b.events[j]["replace"] and b.events[j]["place"] == p and written_row(b, j) == a.line)
    if j is None or b.rows[j]["rule"] or b.reasons[j]:
        return
    q = b.events[j]
    if (q["at"] != b.blocks[ok.leg]["end"] or outcomes(b, ok.leg) != [y[2][0]]
            or not q["tracked"] or not q["glue"] or not q["drop_live"] or q["drop_origins"]
            or q["absent"] != [p] or q["initialized"] != [p] or q["glue_paths"] != [p]
            or q["arrivals"] != [dict(via=[ok.split, ok.leg], any=True, root=True, parts=[],
                                       absent=True, whole=False)]
            or not follows(b, ok.leg, ok.leg)
            or [t for t in b.blocks[ok.leg]["targets"] if not b.blocks[t[0]]["cleanup"]] != [q["normal"]]
            or rt.origins(q["at"]) != {None} or not q["normal"]):
        return
    assign = only(b.peers(q["normal"], "Assignment", p))
    if (assign is None or b.events[assign]["op"] != "Use"
            or b.events[assign]["type"] != b.v[p["local"]]["ty"]
            or b.site(assign) != b.site(j) or b.site(j)["macros"] or b.site(j)["lowering"]
            or b.site(j)["span"] != b.site(j)["callsite"]
            or not a.span[1] <= b.site(j)["span"][0] < b.site(j)["span"][1] <= z.span[0]
            or not (moves := replacement(b, j, assign, first, second))):
        return
    proof = retained(b, j, graph)
    if not proof or proof[0] != "flag":
        return
    r, = proof[1]
    guard = b.events[r]["guard"]
    if (not whole_runtime(b, r, graph) or not whole_runtime(b, n, graph)
            or guard["flag"] != b.events[n]["guard"]["flag"]
            or graph[guard["off"]]["cleanup"] or guard["off"] == guard["switch"]
            or [k for k in graph[guard["on"]]["targets"] if not graph[k]["cleanup"]] != [guard["off"]]):
        return
    for t, label in anchors(b, p["local"]):
        m = t.m
        key = m.binding
        if (not visible_slot(b, m, label) or m.line != a.line or m.line != m.end or not b.d.on_branch(m)
                or m.column != b.d.columns.get(m.handle) or m.endpoints != (m.handle, None)
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                            and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
            continue
        contexts = [path_context(b, site, t, dep) for site, dep in [(j, None), (i, a), (i, z)]]
        if not all(v and v[0] == label for v in contexts):
            continue
        hits = citations(t, quote(label), spelling(b, first))
        if hits and complete(t, hits):
            via = list(dict.fromkeys([*x[1], *moves, *y[1]]))
            b.record([j, r], hits[:1], "conditional replacement after a successful question", via=via)
            b.record([i, n], hits[1:], "both residuals beside a conditional replacement",
                     via=via, rows={a.line: "return on this departure"})
            return


def run(b):
    for i in b.kind["DropSite"]:
        e = b.events[i]
        if b.rows[i]["rule"] or b.reasons[i] or e["replace"] or not e["absent"]:
            continue
        rt = routes(b.d, b.raw)
        exits = rt.origins(e["at"])
        if len(exits) != 2 or not all(k and k.residual for k in exits):
            continue
        arrivals = states(b, i, rt)
        if not arrivals or sorted(arrivals.values()) != ["intact", "mixed"]:
            continue
        graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
        if (len(graph) != len(b.raw["runtime_graph"])
                or any(k not in graph for x in graph.values() for k in x["targets"])):
            return
        n = flagged(b, i, graph)
        if n is not None:
            pair(b, rt, graph, i, n, arrivals)
