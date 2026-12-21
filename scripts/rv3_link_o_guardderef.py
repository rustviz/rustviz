"""The second Deref borrows the vector behind the first Deref result.

Both operations refer to the same source receiver. The guard itself
and the slice it eventually exposes are different lenders. Verify the
entire chain but cite only the clause for the middle loan.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import on_site, resolved_use
from rv3_link_deref import includes
from rv3_link_issuance import subject
from rv3_link_o_itemrefs import iterations
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import combined
from rv3_link_prepared_refs import anchored
from rv3_link_tandem_derefs import DEREF, captions, chain
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row


def owner(b, init, x, named, key):
    start = x.first if named else init.first
    local = b.events[start]["place"]["local"]
    h = binding(b, key, local)
    pos = b.site(start)["span"]
    if (not h or h[-1] != ("value" if named else "ref")
            or not resolved_use(b, local, pos, True) or b.source(start) != key.name):
        return
    if named:
        return only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                    and h[:2] == tuple(b.site(init.result)["span"]) and h[10:12] == (key.start, key.stop))
    if (sole(b, init.result, {"Borrow"}) == x.first
            and b.events[init.result]["successor"] == b.events[x.first]["at"]
            and b.site(init.result)["span"] == b.site(x.first)["span"]):
        return only(h for h in b.d.hir["parameter"] if h[4:] == (b.owner, local - 1)
                    and h[:2] == (key.start, key.stop))


def proof(b, init, x, y, c, steps):
    n = y.first
    slot = b.events[init.result]["place"]["local"]
    named = bool(b.root(slot))
    start = x.first if named else init.first
    local = b.events[start]["place"]["local"]
    name = b.root(local)
    receiver = name if named else name + ".borrow()"
    line = written_row(b, n)
    if (not name or b.source(n) != receiver or b.source(c.result) != f"{receiver}.{c.function}()"
            or b.events[steps[0]]["loan"] is not None or not includes(b, n, y.result)
            or b.events[y.moved]["ordinal"] != 1 or b.events[y.moved]["op"] != "Call"
            or only(i for i in b.kind["Borrow"] if b.events[i]["place"] == b.events[start]["place"]
                    and written_row(b, i) == line) != start):
        return
    both = [*x.steps(), *y.steps(), *steps, c.result]
    via = [*init.steps(), *both]
    path = outcomes(b, b.events[n]["at"][0])
    if any(outcomes(b, b.events[j]["at"][0]) != path for j in both):
        return
    if path:
        if not named or len(path) != 1 or not (loop := iterations(b, path)):
            return
        via.extend(loop[1])
    row = [t for t in b.participants[local] if t.m.line == line and not t.m.lane]
    point, glyph = (only(t for t in row if t.m.role == role) for role in ("dot", "call"))
    if (not point or not glyph or not dot(b, n, point.m) or point.m.handle != glyph.m.handle
            or point.m.binding != glyph.m.binding or point.m.words != glyph.m.words
            or not owner(b, init, x, named, point.m.binding)):
        return
    cue = "On each pass, " if path else ""
    hits = []
    for t in (point, glyph):
        m = t.m
        if (not m.hit or m.end != line or b.d.stroke_lanes.get(m.id) or not anchored(b, m)
                or m.symbols != (name, "") or tuple(b.site(start)["span"]) not in b.d.tokens[m.handle]
                or subject(b, start, m, roles=("dot", "call")) != (name if named else "*" + name)
                or not all(on_site(b, j, m) and check_path(b, j, m, cue) for j in both)
                or not captions(b, t, name, c.function, named, bool(path), via)):
            return
        # The clause before the slice receiver is the one that names
        # the reborrow for the second deref, also on a joined hover.
        span = [len(t.words[0]) - 2, 1]
        hits.append((t.target, span, span))
    if combined(b, hits[0]):
        return hits, list(dict.fromkeys(j for j in via if j != n))


def run(b):
    for j in b.kind["CallResult"]:
        e = b.events[j]
        if e["callee"] != DEREF or not erased(e["type"]).startswith("&std::vec::Vec<"):
            continue
        vec = erased(e["type"])[1:]
        if not vec.endswith(">") or not (links := chain(b, j, vec)):
            continue
        n = links[2].first
        if not b.rows[n]["rule"] and not b.reasons[n] and (found := proof(b, *links)):
            hits, via = found
            b.record([n], hits, "second Deref borrows the vector behind the guard's Deref result", via=via)
