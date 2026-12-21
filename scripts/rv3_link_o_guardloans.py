"""Loans involving an unnamed Ref or RefMut.

The method receiver lends the cell until the destructor. The Ref to
the guard itself can end earlier, on the return from a method on the
payload or on completion of a write through DerefMut.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import column, on_site, qualifier, resolved_use
from rv3_destruction import single_runtime
from rv3_guards import guard_user
from rv3_link_address import reaches_call
from rv3_link_arguments import temporary
from rv3_link_call_ends import continuous
from rv3_link_deref import includes
from rv3_link_guard_methods import Adjustment
from rv3_link_index_receivers import consumer
from rv3_link_issuance import reference
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_link_phases import input_call, returning
from rv3_observe import only, quote
from rv3_paths import written_row


def receiver(b, i, ty):
    q = b.events[i]
    p = q["place"]
    l = p["local"]
    v = b.v[l]
    x, y = b.site(i)["span"]
    if not p["projection"]:
        return not q["fields"] and "&" + v["ty"] == ty and resolved_use(b, l, [x, y], True)
    if p["projection"] == ["deref"]:
        if q["fields"] or not v["immutable_ref"] or v["ty"] != ty:
            return False
        if not b.scratch(l):
            return resolved_use(b, l, [x, y], True)
        j = only(b.defs[l])
        via = call(b, j) if j is not None and b.events[j]["k"] == "CallResult" else None
        return (via and via.block["callee"] == "std::ops::Deref::deref"
                and via.block["call_source"] == "OverloadedOperator" and set(via.args) == {1}
                and via.block["arguments"][0]["span"] == [x, y]
                and erased(b.events[j]["type"]) == ty and b.reaches(j, i))
    # A captured reference has no local column in the inner body.
    path = p["projection"]
    key = only(r for r in v.get("names", ()) if r["place"] == p)
    return (v["arg"] and v["ty"].startswith("&{closure@") and key and len(path) == 3
            and path[0] == path[2] == "deref" and isinstance(path[1], dict) and "field" in path[1]
            and q["fields"] == [None] and only(u for u in b.d.hir["use"] if u[4] == b.owner
                                               and u[:2] == (x, y) and u[-1] == key["name"]
                                               and list(u[5:7]) == key["source"]["span"]))


def guard(b, g):
    e = b.events[g]
    p = e["place"]
    l = p["local"]
    if (p["projection"] or not b.scratch(l) or not b.v[l]["needs_drop"] or not b.v[l]["ty"].startswith("std::cell::Ref")
            or e["callee"] not in ("std::cell::RefCell::<T>::borrow", "std::cell::RefCell::<T>::borrow_mut")):
        return
    c = call(b, g)
    if (not c or not c.written or c.written[-1] != "method" or set(c.args) != {1}
            or not c.block["method"] or c.function != c.target()
            or e["callee"] != "std::cell::RefCell::<T>::" + c.function or contrary(b, g)):
        return
    u = c.args[1]
    m = b.events[u]
    a = b.definition(u)
    orig = issued(b, a) if a is not None else None
    ty = erased(m["type"])
    base = "&std::cell::RefCell<"
    if (orig is None or reference(b, orig) != a or not b.events[a]["auto_ref"]
            or m["k"] != "Move" or not m["move_out"] or not m["copy_type"] or m["fields"]
            or b.events[orig]["kind"] != "Shared" or not includes(b, orig, g)
            or not reaches_call(b, orig, c) or input_call(b, a, u) != c
            or not ty.startswith(base) or not ty.endswith(">") or not receiver(b, orig, ty)):
        return
    payload = ty[len(base):-1]
    kind = "RefMut" if c.function == "borrow_mut" else "Ref"
    if erased(e["type"]) != f"std::cell::{kind}<'_, {payload}>" or b.v[l]["ty"] != erased(e["type"]):
        return
    fn = only(t for t in b.overlays[1, l] if temporary(b, c, t.m))
    if fn:
        return c, fn.m, kind, payload, [orig, a, u, g]


def write(b, d, end, ty):
    """A replacement may run the old destructor before storing."""
    e = b.events[end]
    k, j = e["at"]
    p = dict(b.events[d]["place"], projection=["deref"])
    a = only(b.peers(e["at"], "Assignment", p))
    w = only(b.peers(e["at"], "ReferentWrite", p))
    if (a is None or w is None or e["successor"] != [k, j + 1] or b.events[a]["successor"] is not None
            or b.events[w]["successor"] is not None or erased(b.events[a]["type"]) != ty
            or b.site(a) != b.site(w) or b.site(w) != b.site(end)):
        return
    if b.reaches(d, a):
        return [a, w]
    prev = only(b.pred[k, j])
    old = only(b.peers(list(prev), "DropSite", p)) if prev and not j else None
    if old is not None:
        site = b.events[old]
        if (site["replace"] and site["normal"] == e["at"] and b.reaches(d, old)
                and edges(b, site["at"]) == [(k, j)] and b.site(old) == b.site(a)):
            return [old, a, w]


def short(b, c, kind, payload):
    g = c.result
    p = b.events[g]["place"]
    i = sole(b, g, {"Borrow"})
    a = reference(b, i) if i is not None else None
    if a is None or b.rows[i]["rule"]:
        return
    q = b.events[i]
    mutable = kind == "RefMut"
    ref = "&mut " if mutable else "&"
    if (q["kind"] != ("Mut { kind: Default }" if mutable else "Shared") or q["loan"] is None
            or q["place"] != p or q["fields"] or b.site(i) != c.site
            or erased(b.events[a]["type"]) != ref + b.v[p["local"]]["ty"]):
        return
    move = sole(b, a, {"Move"})
    cv = call(b, move) if move is not None else None
    if not cv:
        return
    d = cv.result
    r = b.events[d]
    m = b.events[move]
    l = r["place"]["local"]
    target = "std::ops::DerefMut::deref_mut" if mutable else "std::ops::Deref::deref"
    if (cv.args != {1: move} or cv.block["callee"] != target or r["callee"] != target
            or cv.block["call_source"] != "OverloadedOperator" or not cv.block["method"]
            or not m["move_out"] or m["fields"] or m["copy_type"] == mutable
            or m["type"] != b.events[a]["type"] or b.site(move) != cv.site
            or cv.block["arguments"][0]["span"] != c.site["span"] or cv.site["macros"]
            or r["place"]["projection"] or not b.scratch(l)
            or only(u for u in b.defs[l] if not b.events[u]["place"]["projection"]) != d
            or not b.v[l]["ref"] or b.v[l]["immutable_ref"] == mutable
            or erased(r["type"]) != ref + payload or b.v[l]["ty"] != ref + payload
            or not reaches_call(b, i, cv) or not includes(b, i, d)):
        return
    n = only(n for n in b.kind["LoanEnd"] if not b.rows[n]["rule"] and edge_matches(b, i, n))
    if n is None or not continuous(b, i, n):
        return
    via = [a, move, d]
    if b.events[a]["auto_ref"]:
        store = write(b, d, n, payload) if mutable else None
        if store and set(b.defs[l]) == {d, store[-2]}:
            return i, n, "after the write", [*via, *store]
        return
    use = consumer(b, Adjustment(d, i, c.written, mutable))
    if use:
        cuts, _, invoke = use
        if returning(b, i, invoke) == n and b.site(d)["span"] == invoke.site["span"]:
            return i, n, "when " + invoke.function + " returns", [*via, *cuts, invoke.result]


def arrow(b, c, fn, kind, i, n, until):
    l = b.events[i]["place"]["local"]
    for t in b.overlays[1, l]:
        m = t.m
        if (m.role != "arrow" or m.endpoints != fn.endpoints or m.symbols != fn.symbols
                or m.line != m.end or m.line != fn.line or m.lane != fn.lane
                or not all(on_site(b, j, m) for j in (c.result, i, n))):
            continue
        head = quote(f"{c.function} returns a temporary {kind} guard.")
        tail = quote("That borrow ends " + until + ".")
        how = "mutably" if kind == "RefMut" else "immutably"
        hit = t.match([head, quote(f"Rust borrows this guard {how}."), tail],
                      [head, quote(f"Rust borrows the guard {how}."), tail], context=qualifier(b, c.result))
        if agreement(t, hit) not in (None, "On this path, "):
            yield hit


def root(b, orig, payload):
    """Check through one implicit Rc dereference if present."""
    q = b.events[orig]
    p = q["place"]
    ty = f"std::cell::RefCell<{payload}>"
    if not p["projection"] and b.v[p["local"]]["ty"] == ty and not q["fields"]:
        return orig, []
    if p["projection"] != ["deref"] or q["fields"] or not b.scratch(p["local"]):
        return
    d = only(b.defs[p["local"]])
    cv = call(b, d) if d is not None and b.events[d]["k"] == "CallResult" else None
    if (not cv or cv.block["callee"] != "std::ops::Deref::deref" or not cv.block["method"]
            or cv.block["call_source"] != "OverloadedOperator" or set(cv.args) != {1}
            or erased(b.events[d]["type"]) != "&" + ty or not b.reaches(d, orig)
            or cv.block["arguments"][0]["span"] != b.site(orig)["span"]):
        return
    u = cv.args[1]
    a = b.definition(u)
    i = issued(b, a) if a is not None else None
    if (i is None or reference(b, i) != a or b.events[u]["k"] != "Move"
            or not b.events[u]["copy_type"] or not b.events[u]["move_out"]
            or b.events[u]["type"] != b.events[a]["type"] or b.site(i)["span"] != b.site(orig)["span"]
            or b.events[i]["kind"] != "Shared" or not includes(b, i, d)):
        return
    owner = b.events[i]["place"]
    rc = "std::rc::Rc<" + ty + ">"
    if (not owner["projection"] and b.v[owner["local"]]["ty"] == rc and erased(b.events[u]["type"]) == "&" + rc):
        return i, [i, a, u, d]


def outer(b, c, fn, kind, payload, origin):
    proof = root(b, origin, payload)
    if not proof:
        return
    i, via = proof
    q = b.events[i]
    l = q["place"]["local"]
    g = c.result
    p = b.events[g]["place"]
    k = p["local"]
    j = only(n for n in b.users[k] if b.events[n]["k"] == "DropSite" and b.events[n]["place"] == p)
    if (j is None or not b.root(l) or q["loan"] is None or not resolved_use(b, l, b.site(i)["span"], True)
            or not b._reaches(g, j, sibling=lambda n: b.events[n]["k"] in {"Borrow", "LoanEnd", "Copy"})):
        return
    e = b.events[j]
    d = single_runtime(b, j)
    n = only(u for u in b.peers(e["at"], "LoanEnd") if edge_matches(b, i, u)
             and b.events[u]["successor"] == e["normal"])
    if (d is None or n is None or b.rows[n]["rule"] or b.reasons[n] or not continuous(b, i, n)
            or b.events[d]["type"] != b.v[k]["ty"] or written_row(b, n) != fn.line
            or any(v != n and b.events[v]["place"] == q["place"] and written_row(b, v) == fn.line
                   for v in b.kind["LoanEnd"])):
        return
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.lane != fn.lane or m.line != m.end or m.endpoints != (m.handle, None)
                or not on_site(b, i, m) or not on_site(b, n, m) or not binding(b, m.binding, l)
                or not (name := column(b, l, m))):
            continue
        stem = "[Tt]he immutable borrow of " + quote(name + " ends")
        hit = t.match(stem + quote(" when Rust drops the " + kind + " guard."),
                      stem + quote(" at the " + kind + " drop."), context=qualifier(b, n))
        h = agreement(t, hit)
        if h in (None, "On this path, "):
            continue
        for guard_dot in b.participants[k]:
            u = guard_dot.m
            if (u.role != "dot" or u.handle != fn.endpoints[1] or u.binding != b.d.temp_bindings.get(u.handle)
                    or u.line != m.line or u.end != u.line or u.endpoints != (u.handle, None)
                    or u.lane != m.lane or u.column != b.d.columns.get(u.handle) or not on_site(b, j, u)):
                continue
            drop = guard_dot.match(quote("Rust drops the temporary " + kind + " guard here."),
                                   "[Tt]he " + quote(kind + " guard is dropped."), context=qualifier(b, j))
            if agreement(guard_dot, drop) == h:
                yield n, [hit, drop], [*via, j, d]


def run(b):
    for g in b.kind["CallResult"]:
        item = guard(b, g)
        if not item:
            continue
        c, fn, kind, payload, base = item
        short_loan = short(b, c, kind, payload)
        if short_loan:
            i, n, until, steps = short_loan
            # Keep the original paired proof intact for a receiver
            # borrowed by name, including an implicit Deref of Rc.
            if root(b, base[0], payload) and guard_user(b, i, steps[0], kind == "RefMut", g):
                continue
            notice = only(arrow(b, c, fn, kind, i, n, until))
            if notice and not b.reasons[i] and not b.reasons[n]:
                action = "write" if until == "after the write" else "method return"
                b.record([i, n], [notice], "temporary " + kind + " loan through " + action, via=[*base, *steps])
        endpoint = only(outer(b, c, fn, kind, payload, base[0]))
        if endpoint:
            n, hits, extra = endpoint
            b.record([n], hits, "receiver loan through guard destruction", via=[*base, *extra])
