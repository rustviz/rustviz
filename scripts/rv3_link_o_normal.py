"""The unique ordinary end of a slot with separate return departures.

Two MIR drops can share the closing span. Read the unqualified clause
at that close only if every competing site is reached exclusively via
written returns on other rows. A replacement isn't a lexical exit.
"""
from rv3_contact import anchors, on_site
from rv3_departures import routes
from rv3_destruction import (distinct_arrival, empty, payload_dispatch,
                             single_runtime, verify_retained, whole)
from rv3_link_exits import arrival, endpoint, subject
from rv3_link_o_boxonly import contrary
from rv3_link_payloads import agreement
from rv3_flag_words import neighbors
from rv3_observe import WRITERS, only, quote
from rv3_paths import check_path, written_row


def ordinary(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    site = b.site(i)
    v = b.v[l]
    row = written_row(b, i)
    rt = routes(b.d, b.raw)
    bb = b.blocks[e["at"][0]]
    if (not v["user"] or not b.root(l) or p["projection"] or not v["needs_drop"]
            or e["replace"] or not e["drop_live"] or not e["glue"] or not e["tracked"]
            or not e["normal"] or e["at"] != bb["end"] or not bb["real"] or bb["cleanup"]
            or [x for x in bb["targets"] if not b.blocks[x[0]]["cleanup"]] != [e["normal"]]
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or rt.origins(e["at"]) != {None} or not distinct_arrival(b, i) or contrary(b, i)):
        return
    via = []
    seen = set()
    for j in b.users[l]:
        q = b.events[j]
        if j == i or q["k"] != "DropSite" or q["place"] != p or written_row(b, j) != row:
            continue
        if (q["replace"] or b.rows[j]["rule"] or b.site(j)["span"] != site["span"]
                or b.site(j)["macros"] or not (exits := rt.origins(q["at"]))):
            return
        via.append(j)
        for leave in sorted(exits, key=lambda d: d.write if d else ()):
            if not leave or leave.line == row or leave in seen:
                return
            writer = only(b.peers(leave.write, WRITERS, dict(local=0, projection=[])))
            if writer is None or not b.blocks[leave.write[0]]["real"]:
                return
            seen.add(leave)
            via.append(writer)
    return via or None


def retained(b, i, graph):
    """Account for the entire non-cleanup elaboration of this site."""
    e = b.events[i]
    p = e["place"]
    at = e["at"]
    l = p["local"]
    runs = list(b.peers(at, "RuntimeDrop"))
    if not runs:
        return "empty", runs
    if len(runs) != 1 or p not in e["initialized"]:
        return
    n, = runs
    r = b.events[n]
    kept = [k for k, bb in graph.items() if not bb["cleanup"] and bb["at"] == at
            and bb["op"] in ("box", "drop", "call")]
    if (b.rows[n]["rule"] or b.reasons[n] or kept != [r["runtime"][0]]
            or r["variant_gate"] or r["saved"] or r["pointer"]):
        return
    if not r["guard"]:
        if single_runtime(b, i) == n and r["type"] == b.v[l]["ty"]:
            return "whole", runs
        return
    if r["guard"]["switch"] not in graph:
        return
    place = verify_retained(b, e, r, graph)
    if (not place or r["place"] != place or place not in e["initialized"]
            or place not in e["absent"]):
        return
    if place == p and r["type"] == b.v[l]["ty"]:
        return "flag", runs
    if (b.v[l]["ty"] == "std::option::Option<std::string::String>"
            and r["type"] == "std::string::String"
            and place == dict(local=l, projection=[dict(downcast=1), dict(field=0)])
            and p not in e["absent"] and only(payload_dispatch(b, e, r, graph)) == "Some"):
        return "payload", runs


def receipts(b, i, shape, graph):
    l = b.events[i]["place"]["local"]
    for t, label in anchors(b, l):
        m = t.m
        key = m.binding
        if (not on_site(b, i, m) or m.line != m.end or m.endpoints != (m.handle, None)
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                            and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
            continue

        def plain(mark, seq, start, size):
            return (not any(p for p, _ in seq[start:start+size]) and check_path(b, i, mark, ""))

        def read(x, y):
            return t.match(x, y, context=plain)

        if shape == "empty":
            hit = empty(b, i, label, read, graph)
        elif shape == "payload":
            name = quote(label)
            hit = read(["Rust checks the variant of " + name + r" to decide what to drop\.",
                        "Rust drops the String in " + name + r" only if its drop flag is set\."],
                       ["Rust checks the variant of " + name + r"\.",
                        "The String in " + name + r" dropped only if its flag is set\."])
        else:
            hit = whole(b, i, t, label, read, shape == "flag")
        if (agreement(t, hit) == ""
                and (shape != "payload" or neighbors(t, label, [hit], replace=False))):
            yield t, label, hit


def separate(b, i):
    """Individual lexical exits require the entire set of receipts.

    The ordinary unguarded drop shares its scope clause with that
    proof. It cannot stand alone if one of the other captions breaks.
    """
    l = b.events[i]["place"]["local"]
    ends = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd"]
    return bool(ends) and all(arrival(b, n) for n in ends)


def lexical(b, i, t, label):
    e = b.events[i]
    n = only(b.peers(e["normal"], "ScopeEnd", e["place"]))
    if (n is None or b.reasons[n] or not endpoint(b, n) or separate(b, i)
            or b.site(n)["span"] != b.site(i)["span"]
            or b.pred.get(tuple(e["normal"])) != {tuple(e["at"])}
            or subject(b, n, t.m) != label or not check_path(b, n, t.m, "")):
        return
    for j in b.users[e["place"]["local"]]:
        if j == n or b.events[j]["k"] != "ScopeEnd":
            continue
        end = b.events[j]
        before = only(b.pred.get(tuple(end["at"]), ()))
        if not before:
            return
        earlier = only(k for k in b.peers(list(before), "DropSite", e["place"])
                       if b.events[k]["normal"] == end["at"])
        if earlier is None or written_row(b, earlier) != t.m.line or earlier == i:
            return
    hit = t.match(quote(label + " goes out of scope."), quote(label) + r" (?:leaves|goes out of) scope\.")
    if agreement(t, hit) == "":
        return n, hit


def run(b):
    graph = None
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (via := ordinary(b, i)):
            continue
        if graph is None:
            graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
            if (len(graph) != len(b.raw["runtime_graph"])
                    or any(j not in graph for r in graph.values() for j in r["targets"])):
                return
        proof = retained(b, i, graph)
        if not proof:
            continue
        shape, runs = proof
        if shape == "whole" and separate(b, i):
            continue
        part = only(receipts(b, i, shape, graph))
        if part:
            t, label, hit = part
            b.record([i, *runs], [hit], "normal close separate from early returns, " + shape, via=via)
            if end := lexical(b, i, t, label):
                n, scope = end
                b.record([n], [scope], "storage after drop at unique normal close", via=[i, *runs, *via])
