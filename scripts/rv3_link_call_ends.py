"""Call edges for projected references and distinct formatting loans."""
from collections import defaultdict

from rv3_arguments import sole
from rv3_borrows import (
    FORMATTERS, edge_matches, formatting_macro, issued, issue_store, loan_key, macro_call,
)
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, on_site, qualifier
from rv3_inventory import region_points
from rv3_lending import end_phrases
from rv3_link_branch_ends import names, unique
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_receipts import inputs


def continuous(b, i, n):
    """Every real incoming path passes the Ref within the region.

    For a projection absent from BorrowSet use the inferred region
    of that specific Ref. For indexed loans also require the exported
    exit. Neither an earlier kill nor a bypass can reach the call.
    """
    q, e = b.events[i], b.events[n]
    if not edge_matches(b, i, n):
        return False
    indexed = q["loan"] is not None
    regions = b.raw["indexed" if indexed else "inferred"]
    points = set(region_points(regions.get(str(q["region"]), "")))
    start = tuple(q["at"])
    if (start not in points or tuple(e["successor"]) in points
            or not b.blocks[e["successor"][0]]["real"]):
        return False
    if not indexed and any(loan["at"] == q["at"] for loan in b.raw["loans"]):
        return False
    cut = {tuple(p) for p, loan in b.raw["region_exits"] if loan == q["loan"]}
    seen = set()
    todo = [tuple(e["at"])]
    while todo:
        pt = todo.pop()
        if pt in seen:
            continue
        seen.add(pt)
        k, j = pt
        if pt not in points or not b.blocks[k]["real"] or b.blocks[k]["cleanup"]:
            return False
        if pt == start:
            continue
        if pt in cut or pt == (0, 0):
            return False
        if j:
            todo.append((k, j - 1))
        else:
            prev = [p for p in b.pred.get(pt, ()) if pt in edges(b, list(p))]
            if not prev:
                return False
            todo.extend(prev)
    return start in seen


def move(b, a, op):
    n = sole(b, a, {"Move"})
    if n is None:
        return
    m = b.events[n]
    if (m["op"] == op and m["move_out"] and m["copy_type"] and m["type"] == b.events[a]["type"]
            and m["place"] == b.events[a]["place"] and b.definition(n) == a):
        return n


def packed(b, n, kind):
    m = b.events[n]
    w = only(b.peers(m["at"], "Assignment"))
    if w is None or (inputs(b, w) or {}).get(m["ordinal"]) != n:
        return
    q = b.events[w]
    if q["aggregate"]["kind"] == kind and not q["place"]["projection"]:
        return w


def taken(b, w, path):
    p = b.events[w]["place"]
    field = dict(p, projection=path)
    i = only(j for j in b.users[p["local"]] if b.events[j]["k"] == "Borrow"
             and b.events[j]["place"] == field and b.reaches(w, j))
    if i is None or b.events[i]["kind"] != "Shared":
        return
    a = issue_store(b, i)
    if a is not None and issued(b, a) == i:
        return i, a


def formatting_input(b, i, a, c):
    """Connect the captured argument to the actual formatter input.

    Follow the slot in the argument tuple, its reborrow for one
    formatting trait, the array and the final Arguments value.
    """
    mac = formatting_macro(b, i)
    if (not mac or FORMATTERS[mac[1]] != c.block["callee"] or macro_call(b, c.result) != mac
            or set(c.args) != {1}):
        return
    first = move(b, a, "Aggregate")
    if first is None or (pack := packed(b, first, "tuple")) is None:
        return
    elem = taken(b, pack, [{"field": b.events[first]["ordinal"]}, "deref"])
    if not elem or (arg := move(b, elem[1], "Call")) is None:
        return
    trait = call(b, arg)
    if (not trait or trait.args != {1: arg} or trait.block["callee"] not in
            ("core::fmt::rt::Argument::<'_>::new_display", "core::fmt::rt::Argument::<'_>::new_debug")):
        return
    sent = move(b, trait.result, "Aggregate")
    if sent is None or (array := packed(b, sent, "array")) is None:
        return
    borrow = taken(b, array, [])
    child = borrow and taken(b, borrow[1], ["deref"])
    if not child or (data := move(b, child[1], "Call")) is None:
        return
    made = call(b, data)
    if (not made or made.block["callee"] != "std::fmt::Arguments::<'a>::new"
            or made.args.get(2) != data or move(b, made.result, "Call") != c.args[1]):
        return
    steps = [first, pack, *elem, arg, trait.result, sent, array, *borrow, *child, data, made.result]
    if all(macro_call(b, k) == mac and b.site(k)["macros"] == b.site(i)["macros"] for k in steps):
        return " for formatting", [*steps, c.args[1]]


def projected(b, i, n, m):
    """Tie the displayed access to the base of a dereferenced field
    or pointer chain, even when the reference outlives this expression.
    """
    q = b.events[i]
    p = q["place"]
    path = p["projection"]
    if (q["loan"] is not None or "deref" not in path
            or len(q["fields"]) != sum(isinstance(x, dict) and "field" in x for x in path)):
        return
    a, z = b.site(i)["span"]
    key = m.binding
    if (not only(u for u in b.d.hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z
                 and u[5:7] == (key.start, key.stop) and u[-1] == key.name)
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    if any(j != n and b.events[j]["place"] == p and written_row(b, j) == m.line
           for j in b.kind["LoanEnd"]):
        return
    for suffix in names(b, i, n):
        yield suffix, []


def proof(b, i, n):
    q, e = b.events[i], b.events[n]
    c = call(b, n)
    a = issue_store(b, i)
    if (q["kind"] != "Shared" or q["store"]["projection"] or a is None or issued(b, a) != i
            or not c or b.events[c.result]["successor"] != e["successor"]
            or edges(b, e["at"]) != [tuple(e["successor"])] or not continuous(b, i, n)):
        return
    if q["loan"] is not None:
        if any(j != i and b.events[j]["place"] == q["place"]
               and formatting_macro(b, j) == formatting_macro(b, i) for j in b.kind["Borrow"]):
            return
        fmt = formatting_input(b, i, a, c)
        if not fmt:
            return
        reason = "formatting loan ends on formatter return"
    else:
        fmt = None
        reason = "projected shared borrow ends on return"
    for t in b.participants[q["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or not m.binding or m.line != m.end or m.endpoints != (m.handle, None)
                or not on_site(b, n, m) or not (src := access_name(b, i, m))):
            continue
        for suffix, steps in ([fmt] if fmt else projected(b, i, n, m)):
            stem = "[Tt]he immutable borrow of " + quote(src + suffix + " ends")
            for full, brief in end_phrases(b, n):
                hit = t.match(stem + quote(" " + full + "."), stem + quote(brief + "."),
                              context=qualifier(b, n))
                if hit and unique(t, hit):
                    yield hit, reason, [i, a, *steps, c.result]


def call_ends(b):
    sources = defaultdict(list)
    for i in b.kind["Borrow"]:
        q = b.events[i]
        if (not b.rows[i]["rule"] and b.root(q["place"]["local"])
                and (q["loan"] is None or formatting_macro(b, i))):
            sources[loan_key(q)].append(i)
    for n in b.kind["LoanEnd"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        i = only(sources[loan_key(b.events[n])])
        if i is not None and (result := only(proof(b, i, n))):
            hit, reason, via = result
            b.record([n], [hit], reason, via=via)
