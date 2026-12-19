"""Check an ordered list of remaining destructors after a break moves a field."""
from rv3_contact import anchors, column, field_at
from rv3_departures import routes
from rv3_link_exits import endpoint
from rv3_link_jumps import arm, break_value, decisions, identified, route
from rv3_link_o_parts import chain
from rv3_observe import READS, only, quote
from rv3_paths import check_path
from rv3_transfers import noncopy


def result(b, w, move):
    """The field goes directly to the result, or to its exact tuple input."""
    dest, read = b.events[w], b.events[move]
    if (dest["k"] != "Assignment" or dest["successor"] or dest["constant"]
            or read["ordinal"] != 0 or read["op"] != "Use" or not noncopy(read)
            or only(b.peers(read["at"], READS)) != move or b.site(move)["macros"]
            or b.site(move)["lowering"] or b.site(move)["span"] != b.site(move)["callsite"]):
        return
    if (dest["op"] == "Use" and read["at"] == dest["at"] and b.site(w) == b.site(move)
            and read["type"] == dest["type"]):
        return [w, move]
    if (dest["op"] != "Aggregate" or not (shape := dest.get("aggregate"))
            or shape["kind"] != "tuple" or shape["constants"] or shape["arity"] != 2):
        return
    a = only(b.peers(read["at"], "Assignment"))
    if a is None:
        return
    store = b.events[a]
    l = store["place"]["local"]
    slot = only(r for r in b.d.hir["product_expr"] if r[4] == b.owner
                and r[:2] == tuple(b.site(w)["span"]) and r[6:] == ("tuple", 2))
    if (not slot or store["op"] != "Use" or store["place"]["projection"] or not b.scratch(l)
            or store["type"] != read["type"] or b.site(a) != b.site(move) or only(b.defs[l]) != a):
        return
    h = only(r for r in b.d.hir["member_expr"] if r[4:6] == slot[4:6] and r[:2] == tuple(b.site(a)["span"]))
    k = only(b.peers(dest["at"], "Move", store["place"]))
    if not h or h[6] not in range(2) or k is None:
        return
    u = b.events[k]
    if (noncopy(u) and u["op"] == "Aggregate" and u["ordinal"] == h[6]
            and u["type"] == read["type"] and b.definition(k) == a
            and only(j for j in b.peers(dest["at"], READS) if b.events[j]["ordinal"] == h[6]) == k):
        return [w, k, a, move]


def target(b, i, n):
    js = [x for x in b.d.hir["jump"] if x[4] == b.owner]
    case = only(route(b, n, js))
    if case:
        jp, loop, w = case
        if (jp[7] == "break" and case == only(route(b, i, js))
                and b.d.hir["exits"].count(jp[:4] + loop[:4]) == 1):
            return jp, w
        return
    # Labelled blocks have their own initializer. The MIR write must go
    # straight into its declared result, with the same closing scope.
    end = b.site(n)["span"][1]
    block = only(x for x in b.d.hir["label"] if x[1] == end and x in b.d.hir["block"])
    if not block:
        return
    jp = only(x for x in js if block[0] < x[0] < x[1] < end and x[7] == "break")
    init = only(x for x in b.d.hir["initializer"] if x[:4] == block and x[4] == b.owner)
    if not jp or jp[2] != jp[3] or not init or b.d.hir["break"].count(jp[:4]) != 1:
        return
    w = break_value(b, i, jp)
    if w is None or w != break_value(b, n, jp):
        return
    v = b.v[b.events[w]["place"]["local"]]
    label = b.d.source[block[0]:block[1]].split(b":", 1)[0].strip()
    if (v["user"] and v["source"]["span"] == v["source"]["callsite"] == list(init[10:12])
            and not v["source"]["macros"] and label.startswith(b"'")
            and b.d.source[jp[0]:b.site(w)["span"][0]].split() == [b"break", label]
            and block[0] < b.v[b.events[i]["place"]["local"]]["source"]["span"][0] < jp[0]
            and only(r for r in b.d.hir["label"] if r[0] < jp[0] < jp[1] < r[1]) == block):
        return jp, w


def parts(b, i):
    site = b.events[i]
    if site["replace"] or len(site["absent"]) != 1 or not site["arrivals"]:
        return
    p, = site["absent"]
    l = p["local"]
    path = [dict(local=l, projection=p["projection"][:j]) for j in range(len(p["projection"]) + 1)]
    if (len(path) < 2 or l != site["place"]["local"] or site["initialized"] != path[:-1]
            or site["glue_paths"] != path):
        return
    runs = chain(b, i)
    if not runs or len(runs) > 2:
        return
    n = only(b.peers(site["normal"], "ScopeEnd", site["place"]))
    if (n is None or not endpoint(b, n) or b.site(n)["span"] != b.site(i)["span"]
            or b.pred.get(tuple(site["normal"])) != {tuple(site["at"])}
            or not (where := target(b, i, n))):
        return
    jp, w = where
    move = only(h for h in b.users[p["local"]] if b.events[h]["k"] == "Move" and b.events[h]["place"] == p)
    if move is None or not (via := result(b, w, move)):
        return
    x, y = b.site(move)["span"]
    if (not jp[0] < x < y <= jp[1] or only(j for j in b.d.hir["jump"] if j[2] == jp[2]) != jp
            or any(not a["root"] or not a["any"] or a["absent"] or a["whole"] or not a["via"]
                   or a["via"][-1] != site["at"][0]
                   or a["parts"] != [dict(place=q, absent=q == p, init=q != p) for q in path[1:]]
                   for a in site["arrivals"])):
        return
    return n, runs, jp, [n, *via]


def paths(b, move, runs, m):
    key = m.binding
    where = b.d.members[key]
    items = {}
    for j in [move, *runs]:
        r = b.events[j]
        fields = r["place"]["projection"]
        if not fields or any("field" not in f for f in fields):
            return
        idx = tuple(f["field"] for f in fields)
        names = [field_at(where, idx[:n + 1]) for n in range(len(idx))]
        if (None in names or names != r["fields"] or any(t[:len(idx)] == idx or idx[:len(t)] == t for t in items)
                or any(name.isdigit() and str(k) != name for k, name in zip(idx, names, strict=True))):
            return
        items[idx] = ".".join([m.column, *names])
    loc = tuple(b.site(move)["span"])
    for name in reversed(b.events[move]["fields"]):
        step = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == loc)
        if not step or str(step[-1]) != name:
            return
        loc = step[6:8]
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == loc)
    kept = list(items)[1:]
    if (use and use[5:7] == (key.start, key.stop) and use[-1] == key.name
            and len(set(items.values())) == len(items) and kept == sorted(kept)):
        return list(items.values())


def caption(b, i, n, runs, jp, via):
    l = b.events[i]["place"]["local"]
    direction = arm(b, jp)
    if not direction:
        return
    for t, name in anchors(b, l):
        m = t.m
        if (m.role != "dot" or m.line != jp[2] or m.line != m.end or not m.hit
                or m.endpoints != (m.handle, None) or not identified(b, l, m) or column(b, l, m) != name
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane or not routes(b.d, b.raw).lane(m, jp[:2])
                or not (names := paths(b, via[-1], runs, m))):
            continue
        if direction[1][-1] == "match":
            if direction[0] not in m.lane.split("/"):
                continue
        elif not decisions(b, n, jp):
            continue
        head, *tail = names
        words = ["Rust drops " + " and ".join(tail) + ".", head + " was moved out."]
        line = list(map(quote, words))
        hit = t.match(line, line)
        if not hit:
            continue
        cues = []
        for seq, (start, _) in zip(t.words, hit[1:], strict=True):
            cue = next((u for u, _ in reversed(seq[:start + 1]) if u), None)
            if (not cue or cue == "On this path, " or seq[start + 1][0]
                    or any(sum(body == w for _, body in seq) != 1 for w in words)
                    or not check_path(b, n, m, cue) or not check_path(b, i, m, cue)):
                break
            cues.append(cue)
        if len(cues) == 2 and cues[0] == cues[1]:
            yield hit


def run(b):
    if not b.kind["RuntimeDrop"] or not b.d.hir["jump"]:
        return
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (proof := parts(b, i)):
            continue
        n, runs, jp, via = proof
        hit = only(caption(b, i, *proof))
        if hit:
            b.record([i, *runs], [hit], "remaining destructors at a field-valued break",
                     via=via, rows={jp[2]: "break carrying the moved field"})
