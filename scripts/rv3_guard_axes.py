"""Read a guarded reference's retirement on the way to a fallback.

The MIR edge with no more uses of this binding must enter a straight
path which retires it before the other body. Recover the outcome from
the bodies reached, independent of negation or target order.
"""
from rv3_inventory import loc
from rv3_observe import only
from rv3_paths import written_row


def walk(b, dest):
    """All normal sites along a single continuation, up to the first choice."""
    seen = set()
    while dest not in seen:
        seen.add(dest)
        bb = b.blocks[dest]
        if not bb["real"] or bb["cleanup"]:
            break
        for i in range(bb["end"][1]+1):
            yield (dest, i)
        nxt = only((k, j) for k, j in bb["targets"] if not b.blocks[k]["cleanup"])
        if not nxt or nxt[1] or nxt[0] in bb.get("invalid", ()):
            break
        dest = nxt[0]


def retirements(b, l, arms, yes, fail):
    """One retirement on each leg, the failure before entering the fallback."""
    place = dict(local=l, projection=[])
    ends = [i for i in b.users[l] if b.events[i]["k"] == "ScopeEnd" and b.rows[i]["lane"] == "normal"]
    if len(ends) != 2 or any(b.site(i).get("ends_slot") != l or b.events[i]["place"] != place for i in ends):
        return
    pairs = []
    for index, dest in enumerate((yes, fail)):
        sites = list(walk(b, dest))
        end = only(i for i in ends if tuple(b.events[i]["at"]) in sites)
        if end is None:
            return
        cutoff = sites.index(tuple(b.events[end]["at"]))
        entered = []
        for j, at in enumerate(sites):
            a, z = b.sites[loc(at)]["span"]
            if arms[index][0] <= a < z <= arms[index][1]:
                entered.append(j)
        if not entered or (index == 0 and min(entered) >= cutoff) or (index == 1 and min(entered) <= cutoff):
            return
        pairs.append(end)
    success, failure = pairs
    if success == failure or b.site(success)["span"] != b.site(failure)["span"]:
        return
    return success, failure


def retirement(b, m):
    from rv3_guard_positions import identity
    key = m.binding
    if (not key or key.body != b.body or b.owner != b.body or m.role not in ("branch_line", "dot")
            or m.endpoints != (m.handle, None) or m.column != key.name
            or b.d.columns.get(m.handle) != key.name or b.binding(m, m.handle) != key):
        return
    l = key.local
    v = b.v[l]
    place = dict(local=l, projection=[])
    if (not v["ref"] or v["immutable_ref"] or v["needs_drop"] or v["guard_ref"]
            or b.root(l) != key.name):
        return
    view = only(info for n in b.kind["Assignment"]
                if b.v[b.events[n]["place"]["local"]]["guard_ref"]
                and (info := identity(b, n)) and b.events[info[0]]["place"] == place)
    if not view:
        return
    issue, _, g, name = view
    branch = g[5]
    if g[6] or name != key.name or g[2] != g[3] or not g[7] <= key.start < key.stop <= g[8]:
        return
    arms = {a[6]: a for a in b.d.hir["leg"] if a[4:6] == (b.owner, branch)}
    if set(arms) != {0, 1} or any(a[-1] != "match" for a in arms.values()):
        return
    if (m.lane.split("/")[-1] != f"{branch}.1"
            or any(a[4:6] == g[4:6] and a != g for a in b.d.hir["guard"])):
        return
    switch = only(k for k, bb in enumerate(b.blocks)
                  if bb.get("switch") and bb["real"] and not bb["cleanup"]
                  and g[0] <= b.sites[loc(bb["end"])]["span"][0]
                  < b.sites[loc(bb["end"])]["span"][1] <= g[1])
    if switch is None:
        return
    bb = b.blocks[switch]
    tested = bb.get("tested")
    if (not tested or tested["projection"] or b.v[tested["local"]]["ty"] != "bool"
            or len(bb["targets"]) != 2 or bb.get("invalid") or bb["end"][1] != 0
            or b.sites[loc(bb["end"])]["macros"]):
        return
    origin = b.events[issue]["at"][0]
    call = b.blocks[origin]
    if (not call.get("method") or call["call_source"] != "Normal"
            or tuple(bb["end"]) not in walk(b, origin)
            or b.sites[loc(call["end"])]["span"] != b.sites[loc(bb["end"])]["span"]):
        return
    exit_edge = only(i for i in b.peers(bb["end"], "ReferenceBranch", place)
                     if not b.events[i]["imaginary"])
    if exit_edge is None:
        return
    fail = b.events[exit_edge]["successor"]
    yes = only(t for t in bb["targets"] if t != fail)
    if fail not in bb["targets"] or fail[1] or not yes or yes[1]:
        return
    pair = retirements(b, l, arms, yes[0], fail[0])
    if not pair:
        return
    success, failure = pair
    row = only(k for k, v in b.d.physical.items() if v == g[2])
    if not row or written_row(b, failure) <= g[2]:
        return
    if m.role == "dot":
        if m.line != m.end or m.line != written_row(b, failure):
            return
    else:
        if m.line != m.end or m.line != g[2]:
            return
        node = only(e for mark, e in b.d.strokes if mark.id == m.id)
        if node is None or node.get("data-rv-incoming") != "true":
            return
    prefix = f"If the guard fails on L{row}, "
    readings = {}
    for style, verb in enumerate(("goes out of scope", "leaves scope")):
        claim = f"{name} {verb} then."
        if m.words[style] != prefix + claim:
            return
        readings[style] = {failure: (prefix, claim)}
    return readings
