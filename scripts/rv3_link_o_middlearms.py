"""The last use of a mutable parameter moved into a middle match arm.

Prove both Option discriminants on a tuple of shared references.
The false edge in the checked graph is not an execution edge. Follow
the real edge to the binding, then check the local's own closing brace.
"""
from dataclasses import dataclass

from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_contact import column, on_site, resolved_use
from rv3_inventory import loc, region_points
from rv3_link_branch_ends import decision
from rv3_link_o_chaincuts import packed_ref
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_patterns import path_to
from rv3_observe import only
from rv3_paths import outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy, using


@dataclass
class Transfer:
    assignment: int
    move: int
    last: int
    boundary: int
    close: int
    via: list
    source: tuple
    arrow: tuple
    receipt: tuple
    scope: tuple


def switches(b, block, leg):
    cases = outcomes(b, block)
    if len(cases) != 2 or [t[:2] for t in cases] != [("variant", "Some"), ("variant", "None")]:
        return
    first, second = cases
    if (first[3] != second[2] or not all(selection(b, t) for t in cases)
            or first[4] is None or second[4] is None):
        return
    # The None stub has an imaginary edge to a later arm for checking.
    stub = b.blocks[second[3]]
    when_some = dict(b.blocks[second[2]]["switch"]).get("1")
    guard = b.sites[loc(stub["end"])]
    if (not stub["checked"] or not stub["real"] or stub["cleanup"] or when_some is None or when_some == block
            or stub["end"] != [second[3], 0] or stub["targets"] != [[block, 0]]
            or edges(b, stub["end"]) != [(block, 0)] or b.pred[block, 0] != {tuple(stub["end"])}
            or guard["macros"] or guard["span"] != guard["callsite"] or guard["span"] != list(leg[8:10])
            or stub["checked_targets"] != [[block, 0], [when_some, 0]]):
        return
    first_slot = b.events[first[4]].get("input")
    if not first_slot:
        return
    l = first_slot["local"]
    w = only(b.defs[l])
    if w is None or not b.scratch(l):
        return
    store = b.events[w]
    site = b.site(w)
    if (store["op"] != "Aggregate" or store["place"]["projection"]
            or store.get("aggregate") != {"kind": "tuple", "arity": 2, "constants": []}
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or not leg[4] < site["span"][0] < site["span"][1] < leg[8]):
        return
    args = inputs(b, w)
    if not args or set(args) != {0, 1}:
        return
    via = [w]
    types = []
    for pos, case in enumerate(cases):
        ref = packed_ref(b, w, args[pos])
        d = decision(b, *case[2:4])
        if (not ref or not d or d[0] != case or len(d[1]) != 2 or d[1][1] != case[4] or not b.reaches(w, case[4])
                or not ref[2].startswith("&std::option::Option<") or not b.events[args[pos]]["move_out"]):
            return
        use, disc = d[1]
        tag = b.events[disc]
        if (tag["op"] != "Discriminant" or tag["input"] != dict(local=l, projection=[dict(field=pos), "deref"])
                or b.site(disc) != site or b.site(use)["span"] != [leg[4], site["span"][1]]
                or b.events[use]["k"] != "Move" or not b.events[use]["move_out"]
                or not tag.get("variants") or [(v["index"], v["name"], v["tag"], v["arity"]) for v in tag["variants"]]
                != [(0, "None", "0", 0), (1, "Some", "1", 1)]):
            return
        u, a, ty = ref
        q = b.events[u]
        if (q["kind"] != "Shared" or not b.v[q["place"]["local"]]["arg"] or q["loan"] is None
                or not all(q[k] == b.raw["loans"][q["loan"]][k] for k in ("kind", "at", "place", "store"))
                or tuple(tag["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
            return
        via.extend([u, a, args[pos], disc, use])
        types.append(ty)
    if erased(store["type"]) == b.v[l]["ty"] == "(" + ", ".join(types) + ")":
        return via, l, types[0]


def payload(b, j, leg, slot, ty):
    target = dict(local=slot, projection=[dict(field=0), "deref", dict(downcast=1), dict(field=0)])
    i = only(u for u in b.kind["Borrow"] if b.events[u]["at"][0] == b.events[j]["at"][0]
             and b.events[u]["place"] == target)
    if i is None:
        return
    e = b.events[i]
    a = issue_store(b, i)
    p = e["store"]
    l = p["local"]
    key = b.d.by_definition.get((b.body, *b.site(i)["span"]))
    decl = binding(b, key, l)
    if (a is None or issued(b, a) != i or e["fields"] != ["0", "0"] or e["kind"] != "Shared"
            or e["loan"] is not None or p["projection"] or not b.v[l]["user"] or b.v[l]["guard_ref"]
            or b.v[l]["ty"] != "&" + ty[len("&std::option::Option<"):-1] or not decl or decl[5] != "ref"
            or not leg[8] <= key.start < key.stop <= leg[9] or b.v[l].get("pattern", {}).get("span") != list(leg[8:10])
            or b.site(i) != b.site(a) or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]
            or not path_to(b, i, j)
            or tuple(e["at"]) not in region_points(b.raw["inferred"].get(str(e["region"]), ""))):
        return
    if b.d.source[leg[8]:leg[9]].decode() == f"(Some({key.name}), None)":
        return i, a


def closing(b, w, leg):
    p = b.events[w]["place"]
    n = only(b.users[p["local"]])
    if n is None:
        return
    e = b.events[n]
    site = b.site(n)
    if (e["k"] == "ScopeEnd" and e["place"] == p and b.reaches(w, n) and path_to(b, w, n)
            and site["span"] == site["callsite"] == [leg[1] - 1, leg[1]] and b.source(n) == "}"
            and site.get("ends_slot") == p["local"] and site["line"] == leg[3]
            and not site["macros"] and not site["lowering"] and b.rows[n]["lane"] == "normal"):
        return n


def selected(b, j, dot):
    m = dot.m
    leg = b.d.leg(m)
    if (not leg or leg[-1] != "match" or "/" in m.lane or not m.lane.endswith(".1")
            or b.d.stroke_lanes.get(m.id) != m.lane or leg[4:8] not in b.d.hir["match"]
            or leg[:4] not in b.d.hir["arm"] or not leg[2] < m.line < leg[3]):
        return
    legs = sorted([h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:11] == leg[4:8] and h[-1] == "match"])
    if (len(legs) != 3 or [t[6] for t in legs] != [0, 1, 2] or len({t[5] for t in legs}) != 1
            or legs[1][:4] + legs[1][7:] != leg or str(legs[1][5]) + ".1" != m.lane):
        return
    proof = switches(b, b.events[j]["at"][0], leg)
    if not proof:
        return
    via, slot, ty = proof
    take = payload(b, j, leg, slot, ty)
    if not take or (end := closing(b, take[1], leg)) is None:
        return
    return leg, [*via, *take, end]


def whole(t, pair):
    if t.words == pair:
        return t.target, [0, len(pair[0])], [0, len(pair[1])]


def marks(b, j, w, close, dot, leg):
    e, value = b.events[j], b.events[w]
    m = dot.m
    l, r = e["place"]["local"], value["place"]["local"]
    old = m.binding
    new = b.d.by_definition.get((b.body, *b.v[r]["source"]["span"]))
    if (not binding(b, old, l) or not binding(b, new, r) or not leg[0] < new.start < new.stop < leg[1]
            or not resolved_use(b, l, b.site(j)["span"], True)
            or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == tuple(b.site(j)["span"])
                        and h[10:12] == (new.start, new.stop) and leg[0] < h[6] < h[7] < leg[1])
            or not {(old.start, old.stop), tuple(b.site(j)["span"])} <= b.d.tokens[m.handle]):
        return
    dst = only(t for t in b.participants[r] if t.m.role == "dot" and t.m.binding == new and t.m.line == m.line)
    if not dst:
        return
    h = dst.m.handle
    link = only(t for t in b.lines[m.line] if t.m.role == "arrow" and t.m.endpoints == (m.handle, h))
    bye = only(t for t in b.lines[leg[3]] if t.m.role == "dot" and t.m.handle == h)
    if (not link or not bye or (new.start, new.stop) not in b.d.tokens.get(h, ())
            or link.m.symbols != (m.symbols[0], dst.m.symbols[0]) or bye.m.symbols != dst.m.symbols
            or dot.m.endpoints != (m.handle, None) or dst.m.endpoints != (h, None) or bye.m.endpoints != (h, None)
            or any(t.m.lane or b.d.stroke_lanes.get(t.m.id) for t in (dst, link, bye))
            or any(t.m.line != t.m.end or not t.m.hit or not b.d.on_branch(t.m) or not on_site(b, k, t.m)
                   for t, k in ((dot, j), (link, j), (dst, w), (bye, close)))):
        return
    a, z = old.name, new.name
    if (any(column(b, r, t.m) != z or t.m.binding != new for t in (dst, bye))
            or column(b, l, m) != a or column(b, l, link.m, 0) != a or column(b, r, link.m, 1) != z):
        return
    head = "In the (Some, None) arm, "
    # The summary of both last uses can precede or follow the
    # move. The two styles must present the same complete sequence.
    direct = [(head, f"this is the last direct use of the reference in {a}."), (head, f"last direct use of {a}.")]
    summary = [("", f"This function needs no further direct use of {a} or {z}."),
               ("", f"No more direct uses of {a} or {z}.")]
    moved = [[("", f"{a}’s value has moved to {z}."), ("", f"You can’t use {a}.")],
             [("", f"{a} moved to {z}."), ("", "Unusable.")]]
    src = (whole(dot, [[direct[k], summary[k], *moved[k]] for k in (0, 1)])
           or whole(dot, [[direct[k], *moved[k], summary[k]] for k in (0, 1)]))
    dest = whole(dst, [[(head, f"{z} now holds a mutable reference moved from {a}."),
                        ("", f"There are no further direct uses of this reference in {z}.")],
                       [(head, f"{z} gets a mutable reference moved from {a}."),
                        ("", f"No further direct use of this reference in {z}.")]])
    arrow = whole(link, [[(head, f"move from the mutable reference in {a} to {z}.")],
                         [(head, f"move from {a} to {z}.")]])
    scope = whole(bye, [[(head, f"{z} goes out of scope.")], [(head, f"{z} leaves scope.")]])
    if src and dest and arrow and scope:
        return src, arrow, dest, scope


def proofs(b):
    for n in b.kind["ReferenceLastUse"]:
        e = b.events[n]
        p = e["place"]
        l = p["local"]
        v = b.v[l]
        if (not v["arg"] or not v["ref"] or v["immutable_ref"] or not v["ty"].startswith("&mut ")
                or p["projection"] or e["also_defines"] or b.defs[l] or b.rows[n]["lane"] != "normal"):
            continue
        j = only(b.peers(e["at"], "Move", p))
        w = only(b.peers(e["at"], "Assignment"))
        k = only(b.peers(e["at"], "CallerBoundary", p))
        if (j is None or w is None or k is None or using(b, w) != j or b.users[l] != [j]
                or b.events[k]["imaginary"] or edges(b, e["at"]) != [tuple(b.events[k]["successor"])]
                or not noncopy(b.events[j]) or b.events[j]["fields"] or b.events[w]["fields"]
                or b.events[w]["successor"] is not None or b.events[w]["place"]["projection"]
                or any(b.site(u) != b.site(n) or b.rows[u]["lane"] != "normal" for u in (k, w, j))
                or b.site(n)["span"] != b.site(n)["callsite"] or b.site(n)["macros"]):
            continue
        r = b.events[w]["place"]["local"]
        if (not b.v[r]["user"] or not b.v[r]["ref"] or b.v[r]["arg"] or b.v[r]["guard_ref"]
                or b.defs[r] != [w] or v["ty"] != b.v[r]["ty"]
                or any(erased(b.events[u]["type"]) != v["ty"] for u in (w, j))):
            continue
        t = only(t for t in b.participants[l] if t.m.role == "dot" and t.m.line == written_row(b, n))
        if t and (path := selected(b, j, t)):
            leg, via = path
            close = closing(b, w, leg)
            if (close is None or b.events[close]["at"][0] != e["at"][0]
                    or not path_to(b, close, via[-1])):
                continue
            if hits := marks(b, j, w, close, t, leg):
                yield Transfer(w, j, n, k, close, via, *hits)


def run(b):
    for t in proofs(b):
        path = [*t.via, t.move, t.assignment, t.boundary]
        if not b.rows[t.last]["rule"] and not b.reasons[t.last]:
            b.record([t.last], [t.source, t.arrow, t.receipt], "last direct use in the selected tuple arm",
                     via=path + [t.close])
        if not b.rows[t.close]["rule"] and not b.reasons[t.close]:
            b.record([t.close], [t.receipt, t.scope], "new reference holder leaves the selected tuple arm",
                     via=path + [t.last])
