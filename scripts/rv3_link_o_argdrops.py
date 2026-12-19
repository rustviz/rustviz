"""A numbered input destroyed at the function's closing brace.

The input is the actual unnamed argument. In a ref pattern the separate
named local holds only the reference. Check a whole-place drop of the
original input and its retained destructor, both on the numbered axis.
"""
from rv3_borrows import issued, issue_store
from rv3_boundaries import edges
from rv3_departures import routes
from rv3_destruction import single_runtime
from rv3_link_numbered import attached, entries, pattern, uncued
from rv3_observe import only, quote
from rv3_paths import written_row


def intact(b, i):
    """No writes to the input. Allow just the borrow by a ref parameter."""
    p = b.events[i]["place"]
    l = p["local"]
    v = b.v[l]
    src = v["source"]
    x, y = src["span"]
    if (not v["arg"] or v["user"] or v["ref"] or v["copy_type"] or not v["needs_drop"]
            or src["lowering"] or b.defs[l] or b.root(l)):
        return
    definitions = [d for d in b.d.hir["definition"] if d[4] == b.body and x <= d[0] < d[1] <= y]
    bindings = [h for h in b.d.hir["binding"] if x <= h[0] < h[1] <= y]
    users = [j for j in b.users[l] if j != i]
    if not users:
        return not definitions and not bindings
    j, name, decl = only(users), only(definitions), only(bindings)
    if (j is None or not name or not decl or name[:4] != decl[:4] or name[-1] != decl[4]
            or decl[5] not in ("ref", "mutref") or b.site(j) != src):
        return
    shared = decl[5] == "ref"
    q = b.events[j]
    if (q["k"] != "Borrow" or q["place"] != p or q["store"]["projection"] or q["at"][0] != 0
            or q["kind"] != ("Shared" if shared else "Mut { kind: Default }")):
        return
    k = q["store"]["local"]
    w = b.v[k]
    a = issue_store(b, j)
    return (a is not None and issued(b, a) == j and only(b.defs[k]) == a
            and b.root(k) == name[-1] and w["user"] and not w["arg"] and w["ref"]
            and w["immutable_ref"] == shared and w["source"] == w.get("pattern") == src
            and w["ty"] == ("&" if shared else "&mut ") + v["ty"])


def pair(b, i):
    e = b.events[i]
    p, at = e["place"], e["at"]
    l = p["local"]
    if (p["projection"] or b.raw["kind"] not in ("Fn", "AssocFn") or not b.v[l]["arg"]
            or not e["drop_live"] or not e["normal"] or e["drop_origins"]
            or e["initialized"] != [p] or e["absent"] or not e["glue_paths"]
            or any(path != p for path in e["glue_paths"]) or b.rows[i]["lane"] != "normal"):
        return
    a = only(b.peers([0, 0], "Parameter", p))
    if a is None or not (slot := pattern(b, a)) or not intact(b, i):
        return
    site = b.site(i)
    bb = b.blocks[at[0]]
    body = only(r for r in b.d.hir["body"] if r[4] == b.body)
    if (not body or site["span"] != [body[1] - 1, body[1]] or site["line"] != body[3]
            or b.source(i) != "}" or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or bb["end"] != at or not bb["real"] or bb["cleanup"] or edges(b, at) != [tuple(e["normal"])]
            or routes(b.d, b.raw).origins(at) != {None}):
        return
    if any(not u["via"] or u["via"][-1] != at[0] or u["absent"] or u["parts"]
           or not (u["any"] and u["whole"] and u["root"]) for u in e["arrivals"]):
        return
    n = single_runtime(b, i)
    if n is None or b.rows[n]["rule"] or b.reasons[n] or b.rows[n]["lane"] != "normal":
        return
    r = b.events[n]
    if (r["type"] != b.v[l]["ty"] or r["pointer"] or r["saved"] or r["fields"]
            or only(b.peers(at, "RuntimeDrop")) != n):
        return
    graph = {u["bb"]: u for u in b.raw["runtime_graph"]}
    node = only(u for u in graph.values() if u["at"] == at and not u["cleanup"])
    if (len(graph) != len(b.raw["runtime_graph"]) or not node or node["bb"] != r["runtime"][0]
            or node["flag"] or node["box"] or node["dispatch"] or any(h not in graph for h in node["targets"])
            or only(h for h in node["targets"] if not graph[h]["cleanup"]) is None):
        return
    return a, n, slot


def caption(b, i, a, slot):
    receipts = list(entries(b, a, slot))
    handle = only({h for h, _ in receipts})
    if not handle or len({b.by_target[t].m.role for _, (t, *_) in receipts}) != len(receipts):
        return
    pos = slot[0]
    full = quote(f"The value in parameter {pos} is dropped here.")
    short = quote(f"Parameter {pos} dropped.")
    for t in b.lines[written_row(b, i)]:
        m = t.m
        if (m.role != "dot" or attached(b, a, m) != handle
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane):
            continue
        hit = t.match(full, short, context=uncued)
        if hit and all(len(words) == 1 for words in t.words):
            yield hit


def run(b):
    if not b.kind["Parameter"] or not b.kind["RuntimeDrop"]:
        return
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (case := pair(b, i)):
            continue
        a, n, slot = case
        hit = only(caption(b, i, a, slot))
        if hit:
            b.record([i, n], [hit], "destruction of a numbered parameter", via=[a], parameter_drop=a)
