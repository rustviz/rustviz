"""An indexed loan can be live on just some paths to its region exit.

Read "possible" against two histories at this particular instruction.
An earlier release followed by a join differs from a fresh issuance,
even when both paths visit the very same Ref instruction.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_borrows import edge_matches, issued, issue_store
from rv3_boundaries import edges
from rv3_contact import access_name, anchors, qualifier
from rv3_end_origins import placement, switch
from rv3_inventory import region_points
from rv3_link_branch_ends import decision, heading, unique
from rv3_link_issuance import reference
from rv3_link_phases import reservation
from rv3_members import source
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs


def histories(b, i, n):
    """Follow the product of a MIR point and a bit for this loan.

    Require a rustc exit AND an end of the indexed region before
    considering a previously live path inactive. Re-entry into the
    region alone never makes this loan live again.
    """
    issue, end = b.events[i], b.events[n]
    points = set(region_points(b.raw["indexed"].get(str(issue["region"]), "")))
    start, last = tuple(issue["at"]), tuple(end["at"])
    cut = {tuple(p) for p, loan in b.raw["region_exits"] if loan == issue["loan"]}
    if (last == start or last not in points or start not in points
            or not b.blocks[end["successor"][0]]["real"]
            or tuple(end["successor"]) in points):
        return False
    todo = [((0, 0), False)]
    seen = set()
    while todo:
        point, live = todo.pop()
        block = b.blocks[point[0]]
        if not block["real"] or block["cleanup"] or (point, live) in seen:
            continue
        seen.add((point, live))
        if point == last and (point, not live) in seen:
            return True
        if point == start:
            live = True
        for to in edges(b, list(point)):
            if live and (to in points) != (to not in cut):
                continue
            todo.append((to, live and to not in cut))
    return False


def activated(b, i, a):
    """The activation must immediately follow this reservation."""
    q = b.events[i]
    if (q["k"] != "Reservation" or reference(b, i) != a
            or b.raw["loans"][q["loan"]].get("activate") != [q["at"][0], q["at"][1] + 1]):
        return
    phases = reservation(b, i)
    if phases:
        return [*phases.cuts(), phases.invoke.result]
    sent = sole(b, a, {"Move"})
    if sent is None or b.events[sent]["op"] != "Aggregate" or b.definition(sent) != a:
        return
    m = b.events[sent]
    root = only(b.peers(m["at"], "Assignment"))
    if root is None or (inputs(b, root) or {}).get(m["ordinal"]) != sent:
        return
    product = source(b, root, sent, a)
    if product and product.read == i and product.activation is not None:
        return [i, a, product.activation, sent, root]


def origin(b, i, n):
    q = b.events[i]
    a = issue_store(b, i)
    if (a is None or q["store"]["projection"] or b.rows[i]["rule"]
            or only(b.peers(q["at"], LEND)) != i or not edge_matches(b, i, n)):
        return
    if q["k"] == "Borrow":
        if issued(b, a) == i and "activate" not in b.raw["loans"][q["loan"]]:
            return [i, a]
    else:
        return activated(b, i, a)


def opposite(b, n, j):
    def cases(row):
        e = b.events[row]
        return outcomes(b, e["successor" if switch(b, row) else "at"][0])

    return any(x[0] == y[0] and x[1] != y[1] and x[2] == y[2] and x[3] != y[3]
               for x in cases(n) for y in cases(j))


def distinct(b, i, n, m, prefix, name):
    """A second loan can end on another instruction of the same row.

    Require a different kind, a different explicit holder, or a
    path heading that cannot describe the other loan end.
    """
    issue = b.events[i]
    for j in b.kind["LoanEnd"]:
        e = b.events[j]
        if j == n or e["place"] != issue["place"] or written_row(b, j) != m.line:
            continue
        if e["loan"] is None:
            return False
        other = b.raw["loans"][e["loan"]]
        if (other["kind"] == "Shared") != (issue["kind"] == "Shared"):
            continue
        if name and not other["store"]["projection"]:
            dest = other["store"]["local"]
            if b.scratch(dest) or (b.root(dest) and anchors_differ(b, dest, name)):
                continue
        edge = e["successor"][0] if switch(b, j) else None
        if prefix and opposite(b, n, j) and not check_path(b, j, m, prefix, edge=edge):
            continue
        return False
    return True


def anchors_differ(b, dest, name):
    labels = {" created for " + label for _, label in anchors(b, dest)}
    return labels and name not in labels


def read(b, i, n, t):
    m = t.m
    key = m.binding
    if (m.role != "dot" or not key or m.endpoints != (m.handle, None)
            or m.line != m.end or m.line != written_row(b, n) or not placement(b, n, m)
            or not (src := access_name(b, i, m))):
        return
    a, z = b.site(i)["span"]
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z
               and u[5:7] == (key.start, key.stop) and u[-1] == key.name)
    if not use or b.d.by_definition.get((b.body, key.start, key.stop)) != key:
        return
    issue = b.events[i]
    holder = issue["store"]["local"]
    p = issue["place"]
    if p["projection"][:1] == ["deref"] and not b.v[p["local"]]["ref"]:
        return
    if sum(isinstance(x, dict) and "field" in x for x in p["projection"]) != len(issue["fields"]):
        return
    form = "immutable" if issue["kind"] == "Shared" else "mutable"
    names = {""}
    if b.root(holder):
        names.update(" created for " + label for _, label in anchors(b, holder))
    context = heading(b, n) if switch(b, n) else qualifier(b, n)
    for name in sorted(names):
        stem = quote("possible " + form + " borrow of " + src + name)
        hit = t.match("[Tt]he checker stops tracking a " + stem + " here[.]",
                      "[Aa] " + stem + " ends[.]", context=context)
        if hit and unique(t, hit) and distinct(b, i, n, m, t.words[0][hit[1][0]][0], name):
            return hit


def possible(b):
    issues = defaultdict(list)
    for i in b.kind["Borrow"] + b.kind["Reservation"]:
        issues[b.events[i]["loan"]].append(i)
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None:
            continue
        i = only(issues[e["loan"]])
        if i is None:
            continue
        hits = [hit for t in b.participants[e["place"]["local"]]
                if "possible " in t.m.words[0] and (hit := read(b, i, n, t))]
        if len(hits) != 1 or not (via := origin(b, i, n)) or not histories(b, i, n):
            continue
        if switch(b, n):
            case = decision(b, e["at"][0], e["successor"][0])
            if not case:
                continue
            via.extend(case[1])
        elif edges(b, e["at"]) != [tuple(e["successor"])]:
            continue
        b.record([n], hits, "possible loan at join reaches its indexed exit", via=via)
