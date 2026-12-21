"""The immutable borrow used by a destructor at a multiline replacement.

Rebuild the original address, reborrow, struct input and occupant.
At the normal Drop edge, check that the histories retaining this issue
are exactly those still carrying that occupant, even at a joined store.
A different borrow may still be live in the value being installed.
"""
import re

from rv3_arguments import sole
from rv3_borrows import edge_matches, erased
from rv3_boundaries import edges
from rv3_contact import lane, qualifier, resolved_use
from rv3_destruction import verify_retained
from rv3_inventory import region_points
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference
from rv3_link_o_alternatives import explicit
from rv3_link_o_joinflags import guarded, receipts
from rv3_link_o_rhsdrops import closing, receipt, retained
from rv3_link_o_testends import denotation
from rv3_link_possible import distinct, histories, origin
from rv3_observe import only, quote
from rv3_overwrites import same_place
from rv3_receipts import inputs
from rv3_replacements import plain_drop
from rv3_transfers import noncopy, using
from rv3_writes import written


def aggregate(b, start, destructor):
    u = sole(b, start, {"Move"})
    if u is None:
        return
    source = b.events[start]
    move = b.events[u]
    j = only(b.peers(move["at"], "Assignment"))
    if (j is None or move["place"] != source["place"] or move["type"] != source["type"]
            or move["op"] != "Aggregate" or move["ordinal"] or move["copy_type"] != destructor
            or b.definition(u) != start or inputs(b, j) != {0: u}):
        return
    e = b.events[j]
    p = e["place"]
    v = b.v[p["local"]]
    ag = e["aggregate"]
    site = b.site(j)
    if (e["op"] != "Aggregate" or not ag or ag["kind"] != "struct" or ag["arity"] != 1
            or ag["variant"] or ag["constants"] or len(ag["fields"]) != 1
            or ag["destructor"] != destructor or not e["repr"]["glue"] or e["successor"]
            or p["projection"] or not v["needs_drop"] or v["ty"] != erased(e["type"])
            or v["ty"] != ag["adt"] + "<'_>" or b.site(u) != site
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]):
        return
    x, y = site["span"]
    a, z = b.site(start)["span"]
    if x < a < z < y:
        return u, j


def interior(b, i):
    """A prior destruction is evidence here even when already stated."""
    site = b.events[i]
    p = site["place"]
    bb = b.blocks[site["at"][0]]
    r = plain_drop(b, i)
    if (r is None or not site["tracked"] or not site["drop_live"] or not site["glue"]
            or site["initialized"] != [p] or site["absent"] or site["glue_paths"] != [p]
            or not bb["real"] or bb["cleanup"] or bb["targets"] != bb["checked_targets"]
            or [q for q in bb["targets"] if not b.blocks[q[0]]["cleanup"]] != [site["normal"]]):
        return
    event = b.events[r]
    graph = {g["bb"]: g for g in b.raw["runtime_graph"]}
    node = only(g for g in graph.values() if g["at"] == site["at"] and not g["cleanup"])
    if (node and node["bb"] == event["runtime"][0] and not event["pointer"] and not event["saved"]
            and event["type"] == b.v[p["local"]]["ty"] and verify_retained(b, site, event, graph) == p
            and len([t for t in node["targets"] if not graph[t]["cleanup"]]) == 1):
        return r


def occupant(b, a, d, edit):
    """An initial binding, or a second assignment inside the RHS."""
    drop = b.events[d]
    p = drop["place"]
    l = p["local"]
    chain = aggregate(b, a, True)
    if not chain:
        return
    _, j = chain
    via = list(chain)
    if b.events[j]["place"] != p:
        outer = aggregate(b, j, False)
        if outer:
            _, j = outer
            via.extend(outer)
    if b.events[j]["place"] == p:
        init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == tuple(b.site(j)["span"])
                    and h[10:12] == tuple(b.v[l]["pattern"]["span"]))
        if not init or init[1] >= edit[0]:
            return
    else:
        u = sole(b, j, {"Move"})
        if u is None or b.definition(u) != j:
            return
        k = only(b.peers(b.events[u]["at"], "Assignment", p))
        if k is None or using(b, k) != u or not (h := written(b, k)):
            return
        inner = only(x for x in b.kind["DropSite"] if same_place(b, x) == k)
        rt = interior(b, inner) if inner is not None else None
        if (rt is None or h[-1] != "assign" or h[10:12] != tuple(b.site(j)["span"])
                or not edit[10] < h[0] < h[1] < edit[11] or not resolved_use(b, l, list(h[6:8]), True)
                or b.site(inner) != b.site(k) or b.site(k) != b.site(u) or b.events[u]["copy_type"]
                or b.events[u]["type"] != b.events[j]["type"]):
            return
        via.extend([inner, rt, u, k])
        j = k
    ty = b.events[j]["type"]
    ids = [int(k) for k in re.findall(r"'\?(\d+)", ty)]
    if len(ids) == 1 and drop["drop_origins"] == ids and all(b.events[k]["type"] == ty for k in b.defs[l]):
        return j, via


def incoming(b, end):
    seen = set()
    todo = [end]
    while todo:
        pt = k, off = todo.pop()
        if pt in seen:
            continue
        seen.add(pt)
        bb = b.blocks[k]
        if (not bb["real"] or bb["cleanup"]
                or any(t not in bb["checked_targets"] for t in bb["targets"])):
            return
        if pt == (0, 0):
            continue
        prev = [(k, off - 1)] if off else [u for u in b.pred[pt] if pt in edges(b, list(u))]
        if not prev:
            return
        todo.extend(prev)
    return seen


def present(b, i, c, j, d, n):
    """Track this loan and the old occupant independently to Drop."""
    q = b.events[i]
    drop = b.events[d]
    l = drop["place"]["local"]
    start = tuple(q["at"])
    end = tuple(drop["at"])
    stored = tuple(b.events[j]["at"])
    if not (points := incoming(b, end)) or start not in points or stored not in points:
        return
    region = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    relay = set(region_points(b.raw["inferred"].get(str(b.events[c]["region"]), "")))
    cut = {tuple(at) for at, loan in b.raw["region_exits"] if loan == q["loan"]}
    after = tuple(drop["normal"])
    if end not in region or end not in relay or after in region or after in relay or after not in cut:
        return
    changes = {}
    for u in (*b.defs[l], *b.users[l]):
        e = b.events[u]
        at = tuple(e["at"])
        if at not in points or at == end or u == j or e["k"] not in ("Move", "DropSite", "Assignment", "CallResult"):
            continue
        if e["place"] != drop["place"] or at == stored:
            return
        if e["k"] == "Move" and (not noncopy(e) or erased(e["type"]) != b.v[l]["ty"]):
            return
        changes[at] = u
    arrivals = set()
    seen = set()
    todo = [((0, 0), False, False)]
    while todo:
        state = pt, live, held = todo.pop()
        if state in seen:
            continue
        seen.add(state)
        if pt == end:
            if live != held:
                return
            arrivals.add(live)
            continue
        if pt == start:
            live = True
        if pt == stored:
            if not live:
                return
            held = True
        if held and (pt not in relay or not live):
            return
        if pt in changes:
            held = False
        for to in edges(b, list(pt)):
            if to not in points:
                continue
            if live and (to in region) == (to in cut):
                return
            todo.append((to, live and to not in cut, held))
    if arrivals == {True} and continuous(b, i, n):
        return False, []
    if arrivals == {True, False} and histories(b, i, n) and changes:
        return True, list(changes.values())


def source(b, i, n, d, edit):
    q = b.events[i]
    e = b.events[n]
    if (q["kind"] != "Shared" or q["place"]["projection"] or q["loan"] is None
            or b.raw["loans"][q["loan"]] != {k: q[k] for k in ("at", "kind", "loan", "place", "store")}
            or not (via := origin(b, i, n)) or reference(b, i) != via[1]):
        return
    c = sole(b, via[1], {"Borrow"})
    if c is None:
        return
    relay = b.events[c]
    a = reference(b, c)
    if (a is None or relay["loan"] is not None or relay["kind"] != "Shared" or relay["fields"]
            or relay["place"] != dict(q["store"], projection=["deref"]) or b.site(c) != b.site(i)
            or b.site(via[1]) != b.site(i) or b.site(a) != b.site(i) or b.site(i)["lowering"]
            or b.v[q["store"]["local"]]["ty"] != b.v[relay["store"]["local"]]["ty"]):
        return
    second = only(k for k in b.peers(e["at"], "LoanEnd") if edge_matches(b, c, k)
                  and b.events[k]["successor"] == e["successor"])
    if second is None or not (proof := occupant(b, a, d, edit)):
        return
    j, chain = proof
    if state := present(b, i, c, j, d, n):
        possible, changes = state
        if possible or continuous(b, c, second):
            return possible, [*via, c, a, second, *chain, *changes]


def joined(b, m, edit):
    """The unbranched stroke can start at the close of both branches."""
    row = edit[3]
    if (m.lane or m.line != row or m.end != row or not b.d.on_branch(m) or b.d.stroke_lanes.get(m.id)
            or not any(s.handle == m.handle and s.role == "line" and not s.lane and s.line == row < s.end
                       for s, _ in b.d.strokes)):
        return False
    ending = {(s.role, s.lane) for s, _ in b.d.strokes if s.handle == m.handle and s.line < row == s.end}
    if ending == {("line", "")}:
        return True
    pair = {}
    for role, leg in ending:
        node, _, k = leg.partition(".")
        arm = b.d.legs.get((b.owner, leg))
        if (role != "branch_line" or k not in ("0", "1") or not arm or arm[4:8] != edit[10:14]
                or not only(h for h in b.d.hir["leg"] if h[4] == b.owner and str(h[5]) == node
                            and h[6] == int(k) and h[:4] + h[7:] == arm)):
            return False
        pair[k] = node
    return len(ending) == len(pair) == 2 and pair["0"] == pair["1"]


def reading(b, i, n, edit, possible, head):
    l = b.events[i]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or not m.hit or not m.binding
                or not lane(b, n, m) or not joined(b, m, edit) or not explicit(b, i, m)
                or not (name := denotation(b, i, m)) or not distinct(b, i, n, m, head, "")
                or any(len(seq) != 1 or seq[0][0] != head for seq in t.words)):
            continue
        x, y = b.site(i)["span"]
        if (not any(x < a < z == y for a, z in b.d.tokens[m.handle])
                or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]):
            continue
        if possible and not head:
            hit = t.match(quote("The checker stops tracking a possible immutable borrow of " + name + " here."),
                          quote("A possible immutable borrow of " + name + " ends."), context=qualifier(b, n))
        elif not possible:
            start = ("the" if head else "The") + " immutable borrow of " + name
            hit = t.match(quote(start + " ends here."), quote(start + " ends."), context=qualifier(b, n))
        else:
            continue
        if hit:
            yield hit


def run(b):
    if not b.kind["LoanEnd"]:
        return
    for d in b.kind["DropSite"]:
        drop = b.events[d]
        if not drop["replace"] or drop["place"]["projection"] or not drop["drop_origins"]:
            continue
        w = same_place(b, d)
        if w is None or not (edit := written(b, w)) or not (data := closing(b, d, w, edit)):
            continue
        form, row, via = data
        if form != "assignment" or b.blocks[drop["at"][0]]["checked_targets"] != b.blocks[drop["at"][0]]["targets"]:
            continue
        r = retained(b, d)
        if r is not None:
            match = only(receipt(b, d, w, form, row))
            if not match:
                continue
            mark, proof = match
            head = b.by_target[mark[0]].words[0][0][0]
        else:
            r = guarded(b, d, w)
            if r is None or len(via) != 4 or not (match := only(receipts(b, d, w, edit, via[2:]))):
                continue
            mark, proof = match
            head = ""
        for n in b.peers(drop["at"], "LoanEnd"):
            e = b.events[n]
            if (e["loan"] is None or b.rows[n]["rule"] or b.reasons[n] or e["successor"] != drop["normal"]
                    or b.site(n) != b.site(d)):
                continue
            i = only(i for i in b.kind["Borrow"] if edge_matches(b, i, n))
            if i is None or not (facts := source(b, i, n, d, edit)):
                continue
            possible, path = facts
            if hit := only(reading(b, i, n, edit, possible, head)):
                b.record([n], [hit, mark], "lender released when the old holder is replaced",
                         via=[*path, d, r, *via, *proof], rows={row: "HIR right side ends at this holder drop"})
