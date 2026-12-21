"""Reach an unnamed reborrow from its visible supplier or recipient.

Use a known parent Ref or moved binding. Distinguish the subsequent
DerefMut argument, a tuple operand, and the reference chosen for a join.
"""
from collections import defaultdict

from rv3_borrows import issued, erased, mut_required
from rv3_bound_refs import lender
from rv3_boundaries import edges
from rv3_calls import call
from rv3_link_o_intermediate import FORMS, TIGHT, LIVE, COMPACT, attached, citation, transfer, actual
from rv3_observe import only
from rv3_receipts import inputs
from rv3_transfers import using, noncopy

MOVED = "The reborrow outlasts tracking through the temporary."
PARENT = "The reborrow outlasts tracking through the temporary reference."
INPUT = "Tracking the input reborrow through the temporary reference ends."
KEEPS = "The input reborrow’s lifetime continues."
MOVE_CUT = (((MOVED,), (MOVED,)),)
INPUT_CUT = (((INPUT, LIVE), (COMPACT, KEEPS)),)
PARENT_CUT = (((PARENT,), (COMPACT, LIVE)),)


def moved(b, a, j):
    u, w = b.events[j], b.events[a]
    return (actual(b, j) and noncopy(u) and u["place"] == w["place"]
            and not u["fields"] and u["type"] == w["type"])


def adjustment(b, i, a, n, parent, j, via):
    q = b.events[i]
    p = b.events[parent]["place"]
    l = p["local"]
    c = call(b, j)
    if (p["projection"] or not c or c.args != {1: j} or not moved(b, a, j)
            or not b.reaches(a, j) or not actual(b, c.result)
            or c.block.get("call_source") != "OverloadedOperator"
            or c.block["callee"] != "std::ops::DerefMut::deref_mut"
            or c.block["arguments"] != [b.site(i)] or not c.block.get("method")):
        return
    r = b.events[c.result]
    to = tuple(r["successor"])
    if (edges(b, r["at"]) != [to] or b.pred.get(to) != {tuple(r["at"])}
            or q["at"] != [r["at"][0], r["at"][1]-1] or not b.scratch(r["place"]["local"])
            or list(to) != [b.events[n]["at"][0], 0] or r["place"]["projection"]):
        return
    ty = b.v[l]["ty"]
    if ty == "std::string::String":
        target = "str"
    elif ty.startswith("std::vec::Vec<") and ty.endswith(">"):
        target = "[" + ty[len("std::vec::Vec<"):-1] + "]"
    else:
        return
    if (erased(r["type"]) != "&mut " + target or b.v[r["place"]["local"]]["ty"] != erased(r["type"])
            or b.v[q["place"]["local"]]["ty"] != "&mut " + ty):
        return
    for t in b.participants[l]:
        if not (name := attached(b, t, l, i)):
            continue
        first = (f"Rust calls DerefMut on {name} and gets a mutable reference to {target}.",
                 f"DerefMut on {name} returns a mutable reference to {target}.")
        if hit := citation(b, i, n, t, first, INPUT_CUT):
            yield hit, via + [parent, j, c.result]


def selected(b, i, a, n, j):
    """Exactly two writers. The selected arm has no other exit to the join."""
    q, e, u = b.events[i], b.events[n], b.events[j]
    l = q["store"]["local"]
    k = q["at"][0]
    start = u["at"][0], 0
    terminal = b.blocks[k]["end"]
    if (not actual(b, j) or e["successor"] != terminal or edges(b, terminal) != [start]
            or len(b.defs[l]) != 2 or a not in b.defs[l] or u["at"][1] > 1
            or len(b.pred.get(start, ())) != 2 or tuple(terminal) not in b.pred[start]):
        return False
    other = only(d for d in b.defs[l] if d != a)
    if other is None or not actual(b, other) or b.events[other]["place"] != q["store"]:
        return False
    kk = b.events[other]["at"][0]
    if kk == k or tuple(b.blocks[kk]["end"]) not in b.pred[start]:
        return False
    for v in range(u["at"][1]):
        if b.sites[f"bb{start[0]}[{v}]"].get("ends_slot") in (None, l):
            return False
    return True


def supplier(b, i, n, parent, via):
    p = b.events[parent]["place"]
    l = p["local"]
    if p["projection"] or b.events[parent]["kind"] != "Mut { kind: Default }":
        return
    for t in b.participants[l]:
        name = attached(b, t, l, parent)
        if not name or not mut_required(b, t.m, p):
            continue
        brief = f"{name} borrowed (mutable, requires mut on {name})."
        full = f"the mutable borrow of {name} starts here (requires mut on {name})."
        small = f"Rust borrows {name} mutably here (requires mut on {name})."
        for lead, forms in ((full, FORMS[1:] + TIGHT), (small, PARENT_CUT)):
            if hit := citation(b, i, n, t, (lead, brief), forms):
                yield hit, via + [parent]


def receipt(b, i, n, parent, w, via, form):
    p = b.events[w]["place"]
    l = p["local"]
    who = lender(b, parent)
    if not who or p["projection"] or not b.root(l) or not actual(b, w):
        return
    if form == "tuple":
        who = "*" + who
    for t in b.participants[l]:
        name = attached(b, t, l, i, field=form == "tuple")
        if not name or form == "tuple" and name != b.root(l) + ".1":
            continue
        target = "the Some payload of " + name if form == "some" else name
        verb = "Store" if form == "tuple" else "store"
        first = (f"{target} receives a mutable reference to {who}.",
                 f"{verb} a mutable reference to {who} in {target}.")
        if hit := citation(b, i, n, t, first, FORMS + TIGHT):
            yield hit, via + [parent, w]


def payload(b, i, n, z, w, via):
    move = using(b, z)
    dest = b.events[w]["place"]
    if move is None or not noncopy(b.events[move]) or not actual(b, move) or not actual(b, w):
        return
    p = b.events[move]["place"]
    l = p["local"]
    target = b.root(dest["local"])
    if (not target or dest["projection"] or p["projection"] or not b.root(l)
            or b.v[l]["ty"] != erased(b.events[z]["type"]) or b.v[l]["ty"] != erased(b.events[move]["type"])
            or not b.v[l]["ty"].startswith("&mut ") or b.events[z]["successor"] is not None):
        return
    for t in b.participants[l]:
        name = attached(b, t, l, move)
        key = t.m.binding
        # The same header can have a different declaration in each arm.
        # Require the exact HIR occurrence on this very reference.
        if (not name or not only(u for u in b.d.hir["use"] if u[4] == b.owner
                                 and u[:2] == tuple(b.site(move)["span"])
                                 and u[5:7] == (key.start, key.stop) and u[-1] == key.name)):
            continue
        first = (f"The value moved from {name} supplies a reborrow for the Some payload of {target}.",
                 f"Reborrow the value moved from {name} for the Some payload of {target}.")
        if hit := citation(b, i, n, t, first, MOVE_CUT, inherit=True):
            yield hit, via + [move]


def routes(b, i, a, n):
    q = b.events[i]
    v, l = q["place"]["local"], q["store"]["local"]
    z, j = only(b.defs[v]), only(b.users[l])
    if (not b.scratch(l) or z is None or j is None or b.users[v] != [i] or not actual(b, z)
            or b.events[z]["place"] != dict(local=v, projection=[]) or not b.reaches(z, i)
            or b.site(i) != b.site(z) or q["kind"] != "Mut { kind: Default }" or q["fields"]
            or q["place"]["projection"] not in (["deref"], ["deref", "deref"])):
        return
    u = b.events[j]
    via = [i, a, z]
    parent = issued(b, z)
    if parent is not None:
        if (not actual(b, parent) or b.events[parent]["kind"] != q["kind"]
                or b.events[parent]["loan"] == q["loan"] or not lender(b, parent)):
            return
        if u.get("op") == "Call" and q["place"]["projection"] == ["deref"]:
            yield from adjustment(b, i, a, n, parent, j, via)
            return
    if q["at"][0] != b.events[n]["at"][0]:
        return
    w = only(b.peers(u["at"], "Assignment"))
    if w is None or not actual(b, w):
        return
    dst = b.events[w]
    if q["place"]["projection"] == ["deref", "deref"]:
        if (parent is not None and moved(b, a, j) and b.reaches(a, j) and inputs(b, w) == {1: j}
                and dst["aggregate"] == dict(arity=2, constants=[0], kind="tuple")
                and b.v[v]["ty"] == "&mut std::boxed::Box<" + b.v[l]["ty"][5:] + ">"):
            yield from receipt(b, i, n, parent, w, via + [j], "tuple")
        return
    if not selected(b, i, a, n, j) or dst["place"]["projection"]:
        return
    via += [j, w]
    root = dst["place"]["local"]
    if u["k"] == "Borrow":
        if (parent is not None and issued(b, w) == j and u["place"] == dict(local=l, projection=["deref"])
                and b.root(root) and u["kind"] == q["kind"]):
            yield from supplier(b, i, n, parent, via)
        return
    if not moved(b, a, j):
        return
    if using(b, w) == j:
        if (parent is not None and b.root(root) and b.v[l]["ty"] == erased(dst["type"])
                and b.events[parent]["place"]["projection"] == ["deref"]):
            yield from receipt(b, i, n, parent, w, via[:-1], "binding")
        return
    if (inputs(b, w) != {0: j} or dst["aggregate"].get("name") != "Some"
            or dst["aggregate"].get("variant") != 1 or dst["aggregate"]["arity"] != 1
            or erased(dst["type"]) != "std::option::Option<" + b.v[l]["ty"] + ">"):
        return
    if b.root(root):
        if parent is not None:
            yield from supplier(b, i, n, parent, via)
        else:
            yield from payload(b, i, n, z, w, via)
    elif parent is not None:
        user = only(b.users[root])
        if user is None or not b.scratch(root) or not moved(b, w, user) or not b.reaches(w, user):
            return
        store = only(b.peers(b.events[user]["at"], "Assignment"))
        if store is not None and using(b, store) == user and erased(b.events[store]["type"]) == erased(dst["type"]):
            yield from receipt(b, i, n, parent, store, via + [user], "some")


def run(b):
    if not any("through the temporary" in t.m.words[0] for t in b.by_target.values()):
        return
    uses = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        if b.rows[n]["rule"] or b.reasons[n] or not (chain := transfer(b, n)):
            continue
        matches = list(routes(b, *chain, n))
        if len(matches) == 1:
            hit, via = matches[0]
            uses[hit[0], *hit[1], *hit[2]].append((n, hit, via))
    for group in uses.values():
        if len(group) == 1:
            n, hit, via = group[0]
            b.record([n], [hit], "reborrow tracking ends through its temporary supplier", via=via)
