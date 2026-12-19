"""Returning the result of consuming a callable.

A return arrow anchored at a variable needs the other arrow into the
invocation. The two begin at the same binding, but their destinations
and effects differ. Verify the receiver loss and the empty argument pack.
"""
from rv3_borrows import erased
from rv3_contact import column, on_site
from rv3_link_consumed import linked
from rv3_link_patterns import path_to
from rv3_link_return_refs import exact, invoked
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row


def route(b, i):
    e = b.events[i]
    if (b.body != b.owner or b.raw["kind"] != "Fn" or e.get("callable") != "FnOnce"
            or e["place"] != dict(local=0, projection=[]) or only(b.defs[0]) != i
            or e["fields"] or e["type"] == "()" or erased(e["type"]) != b.v[0]["ty"]
            or not e["successor"] or e["successor"][1] or e["unsize_slice"]
            or b.pred.get(tuple(e["successor"])) != {tuple(e["at"])}
            or not all(b.blocks[k]["real"] and not b.blocks[k]["cleanup"]
                       for k in (e["at"][0], e["successor"][0]))
            or outcomes(b, e["at"][0])):
        return
    frame = invoked(b, i)
    if not frame:
        return
    c, l, via = frame
    n, a, recv, pack, arg = via
    p, r = b.events[n], b.events[recv]
    w, move = b.events[pack], b.events[arg]
    if (b.events[a]["unsize_slice"] or w["unsize_slice"] or not w["unit"]
            or b.site(n) != b.site(a) or c.site != b.site(i) or b.site(recv) != c.site or b.site(arg) != c.site
            or p["type"] != b.events[a]["type"] or r["type"] != p["type"]
            or r["repr"] != p["repr"] or r["place"] != b.events[a]["place"]
            or w["place"] != move["place"] or w["aggregate"] != dict(kind="tuple", arity=0, constants=[])
            or move["type"] != "()" or move["fields"] or w["fields"]
            or not path_to(b, a, pack) or not path_to(b, pack, recv)
            or tuple(c.site["span"]) != c.written[:2] or c.written[8] != written_row(b, i)):
        return
    # An abstract FnOnce parameter need not own a resource at
    # monomorphization. Its caption identifies only a moved value.
    v = b.v[l]
    if v["arg"]:
        start = only(k for k in b.kind["Parameter"] if b.events[k]["place"] == p["place"])
        if b.defs[l] or start is None or v["ref"] or not b.reaches(start, n):
            return
    else:
        start = only(b.defs[l])
        if (not v["ty"].startswith("{closure@") or not p["repr"]["glue"] or not v["needs_drop"]
                or start is None or not b.reaches(start, n)
                or (b.events[start].get("aggregate") or {}).get("kind") != "closure"):
            return
    use = c.written[6:8]
    if (only(h for h in b.d.hir["application"] if h[4] == b.owner and h[6:8] == use) != c.written
            or only(k for k in b.users[l] if b.events[k]["k"] == "Move"
                    and written_row(b, k) == written_row(b, n)) != n):
        return
    return c, l, [*via, start]


def evidence(b, i, c, l, via):
    n = via[0]
    name = b.root(l)
    use = c.written[6:8]
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.lane or m.line != m.end or m.endpoints[1] is not None
                or m.symbols[1] != "caller" or not on_site(b, i, m) or not on_site(b, n, m)
                or exact(b, m, l, use) != name or m.binding or m.column):
            continue
        h = m.endpoints[0]
        key = b.binding(m, h)
        if (not key or key.name != name or not {use, (key.start, key.stop)} <= b.d.tokens.get(h, set())
                or m.words != [f"The call to {name} supplies this function’s return value.",
                               f"{name}’s result is returned."]):
            continue
        receipt = t.match(*map(quote, m.words))
        closure = not b.v[l]["arg"]
        goal = "the closure call" if closure else "the FnOnce call"
        for sent in b.overlays[0, l]:
            move = sent.m
            if (move.role != "arrow" or move.lane or move.line != m.line or move.endpoints[0] != h
                    or move.symbols != (m.symbols[0], name) or move.binding or move.column
                    or linked(b, n, c, l, move, name, True) != name
                    or move.words != [f"Move from {name} to {goal}."] * 2):
                continue
            fn = only(s for s in b.overlays[0, l] if s.m.role == "fn" and s.m.line == m.line == s.m.end
                      and not s.m.lane and not s.m.binding and not s.m.column
                      and s.m.endpoints == move.endpoints and s.m.symbols == move.symbols
                      and on_site(b, i, s.m) and s.m.words == [name, name])
            if not fn:
                continue
            term = "resource" if closure else "value"
            full = [quote(f"{name}’s {term} has moved."), quote(f"You can’t use {name}.")]
            brief = [quote(name + " moved."), quote("Unusable.")]
            for d in b.participants[l]:
                a = d.m
                if (not dot(b, n, a) or a.lane or a.handle != h or a.binding != key
                        or a.symbols != (m.symbols[0], "") or column(b, l, a) != name):
                    continue
                loss = d.match(full, brief, context=lambda _, seq, j, size: not any(p for p, _ in seq[j:j+size]))
                edge = sent.match(*map(quote, move.words))
                glyph = fn.match(quote(name), quote(name))
                if loss and edge and receipt and glyph:
                    yield [receipt, edge, loss, glyph]


def once_returns(b):
    for i in b.kind["CallResult"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (path := route(b, i)):
            continue
        hits = only(evidence(b, i, *path))
        if hits:
            b.record([i], hits, "callable result returned from a consumed receiver", via=path[2])
