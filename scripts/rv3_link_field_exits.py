"""Moving a selected field directly into the return place.

The field marker must tell the reader that the caller receives it.
Check the source projection through the root and each member token on
the transfer arrow. An earlier move may only touch a disjoint field.
"""
from rv3_borrows import erased
from rv3_contact import on_site
from rv3_link_branch_products import condition
from rv3_link_field_drops import arm_dot
from rv3_link_field_joins import path
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot, say
from rv3_observe import only, quote
from rv3_paths import outcomes
from rv3_transfers import arrow_phrase, noncopy, using


def returned(b, i):
    e = b.events[i]
    out = b.v[0]
    if (e["place"] != dict(local=0, projection=[]) or e["k"] != "Assignment"
            or e["successor"] is not None or e["unsize_slice"] or e["fields"]
            or b.raw["kind"] != "Fn" or b.body != b.owner or out["copy_type"] or out["ref"]
            or not out["needs_drop"] or erased(e["type"]) != out["ty"]):
        return
    n = using(b, i)
    if n is None:
        return
    read = b.events[n]
    x, y = b.site(i)["span"]
    if (not noncopy(read) or not read["fields"] or read["type"] != e["type"]
            or read["repr"] != e["repr"] or not read["repr"]["glue"] or b.site(n) != b.site(i)
            or b.site(i)["lowering"] or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]
            or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]):
        return
    split = only(outcomes(b, e["at"][0]))
    if not split or split[0] not in ("bool", "test", "variant"):
        return
    ret = only(h for h in b.d.hir["return"] if h[0] < x < h[1] == y
               and b.d.source[h[0]:x].strip() == b"return")
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.body and h[0] <= x < y <= h[1])
    if split[0] == "variant":
        # A failed let Some(..) can return the disjoint sibling.
        if not ret or leg or split[1] != "None":
            return
        fail = only(h for h in b.d.hir["failure"] if h[4] == b.body and h[0] < ret[0] < y < h[1])
        init = fail and only(h for h in b.d.hir["initializer"] if h[4:] == fail[4:])
        disc = b.events[split[4]]
        first = disc.get("input")
        if (not init or not first or disc["op"] != "Discriminant" or first["local"] != read["place"]["local"]
                or first["projection"] != [{"field": 0}] or read["place"]["projection"] != [{"field": 1}]
                or list(init[:2]) != b.site(split[4])["span"]
                or not only(h for h in b.d.hir["field"] if h[4] == b.body and h[:2] == init[:2])
                or not b.d.source[slice(*fail[10:12])].startswith(b"Some(")):
            return
        leg = fail
    if not leg or not b.blocks[split[2]]["switch"]:
        return
    if not ret and (leg[-1] != "match" or leg[:2] != (x, y) or split[0] != "bool"
                    or b.d.source[leg[11]:leg[12]].decode() != str(split[1]).lower()):
        return
    if ret and not (leg[0] <= ret[0] and ret[1] <= leg[1]):
        return
    return n, bool(ret), split


def origin(b, n, key):
    l = key.local
    v = b.v[l]
    slot = dict(local=l, projection=[])
    if v["arg"]:
        start = only(j for j in b.kind["Parameter"] if b.events[j]["place"] == slot)
        if b.defs[l] or start is None:
            return
    else:
        start = only(b.defs[l])
        if start is None:
            return
        e = b.events[start]
        a = e.get("aggregate")
        if (not a or a["kind"] not in ("tuple", "struct") or a.get("destructor")
                or e["place"] != slot or e["op"] != "Aggregate" or a["arity"] != v["product_fields"]
                or erased(e["type"]) != v["ty"] or not v["user"] or b.site(start)["macros"]):
            return
        names = a.get("fields", list(map(str, range(a["arity"]))))
        if [b.d.members[key].get((j,)) for j in range(a["arity"])] != names:
            return
    via = [start]
    steps = b.events[n]["place"]["projection"]

    def sibling(j):
        read = b.events[j]
        if read["k"] != "Move" or not noncopy(read):
            return False
        arrows = [t.m for t in b.overlays[0, l] if t.m.role == "arrow" and t.m.symbols[1] == "drop"
                  and on_site(b, j, t.m) and path(b, j, t.m) == (key, b.source(j))]
        if len(arrows) != 1 or not any(a != z for a, z in zip(steps, read["place"]["projection"])):
            return False
        via.append(j)
        return True

    if b._reaches(start, n, sibling=sibling):
        return via


def transfer(b, i, n, early, split):
    l = b.events[n]["place"]["local"]
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.lane or m.end != m.line or m.symbols[1] != "caller"
                or m.endpoints[1] is not None or not on_site(b, n, m) or not on_site(b, i, m)
                or not (data := path(b, n, m))):
            continue
        key, src = data
        via = origin(b, n, key)
        mark = m.symbols[0].split(".")
        if (not via or mark[0].split("@")[0] != key.name or mark[1:] != b.events[n]["fields"]
                or src != key.name + "." + ".".join(mark[1:])):
            continue
        ar = say(b, n, t, *arrow_phrase(b, n, src, "the return value"))
        cue = agreement(t, ar)
        if not cue or cue == "On this path, " or not condition(b, i, m, cue):
            continue
        for s in b.lines[m.line]:
            a = s.m
            if (a.role != "dot" or not a.lane or a.column != src or a.binding != key
                    or a.symbols != (m.symbols[0], "") or a.endpoints != m.endpoints
                    or not anchored(b, a) or not condition(b, n, a, cue)
                    or not (dot(b, n, a) if early else arm_dot(b, n, i, a))):
                continue
            want = [[(cue, f"the caller receives ownership of {src} on return.")],
                    [(cue, f"give the caller ownership of {src}.")]]
            if split[0] != "variant":
                want[0].append(("", f"This provides the value moved from {src} for the return value."))
                want[1].append(("", f"The value moved from {src} supplies the return value."))
            if s.words == want:
                related = via + ([split[4]] if split[0] == "variant" else [])
                yield [ar, (s.target, [0, len(want[0])], [0, len(want[1])])], related


def field_exits(b):
    for i in b.defs[0]:
        if b.rows[i]["rule"] or b.reasons[i] or not (data := returned(b, i)):
            continue
        if not b.rows[data[0]]["rule"] and not b.reasons[data[0]] and (proof := only(transfer(b, i, *data))):
            b.record([i, data[0]], proof[0], "move a selected field to the caller", via=proof[1])
