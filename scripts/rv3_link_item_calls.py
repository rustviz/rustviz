"""Passing the current loop item on a column shared by several loops.

A repeated handle need not have a single global binding. Resolve the
use at this particular call. The definition, its iterator result,
the HIR operand, the call glyph, the dot and the arrow must agree.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import on_site, qualifier, ref_kind
from rv3_link_consumed import destinations
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import loop_result, outcomes
from rv3_transfers import item_field, noncopy, payload, using


def binding(b, n, m):
    """Independent check for the source endpoint of an item arrow."""
    p = b.events[n]["place"]
    l = p["local"]
    v = b.v[l]
    pattern = v.get("pattern")
    span = tuple(b.site(n)["span"])
    name = b.root(l)
    if (not name or not pattern or pattern["lowering"] != ["Desugaring(ForLoop)"]
            or m.role != "arrow" or m.line != m.end or m.lane or not on_site(b, n, m)
            or m.endpoints[1] is not None or not m.endpoints[0] or p["projection"]
            or b.site(n)["macros"] or b.site(n)["lowering"] or list(span) != b.site(n)["callsite"]):
        return
    h = m.endpoints[0]
    if (h in b.d.chosen or b.d.columns.get(h) != name or m.symbols[0].partition("@")[0] != name
            or span not in b.d.tokens[h] or not only(j for j, tokens in b.d.tokens.items() if span in tokens)):
        return
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == span)
    if not use or use[-1] != name or use[2] != m.line or use[3] != m.line or b.source(n) != name:
        return
    key = b.d.loop_declarations.get((h, use[7]))
    if (not key or (key.body, key.local, key.name) != (b.body, l, name)
            or (key.start, key.stop, key.line, key.line) != use[5:9]
            or b.d.equivalent[b.body, key.start, key.stop] != [key]
            or not only(r for r in b.d.hir["definition"] if r[:4] == use[5:9] and r[4] == b.owner and r[-1] == name)
            or v["source"]["span"] != list(use[5:7]) or key.line >= m.line):
        return
    loop = only(r for r in b.d.hir["cycle"] if r[4] == b.owner and list(r[:2]) == pattern["callsite"])
    a, z = pattern["span"]
    if not loop or not loop[0] <= a <= key.start < key.stop <= z < span[0] < span[1] <= loop[1]:
        return
    # A second occurrence on the same row or a competing endpoint
    # cannot borrow this one use's token.
    other = [q for q in b.d.hir["use"] if q[4] == b.owner and q[2] == m.line and q[:2] in b.d.tokens[h]]
    if other == [use]:
        return key


def item(b, n, key):
    l = key.local
    a = only(b.defs[l])
    j = using(b, a) if a is not None else None
    if (j is None or b.events[a]["place"] != b.events[n]["place"]
            or not b.reaches(a, n) or not path_to(b, a, n)):
        return
    source = payload(b, j)
    if not source or not noncopy(b.events[j]):
        return
    case, pos, variant, _, extra = source
    i = loop_result(b, case)
    paths = outcomes(b, b.events[n]["at"][0])
    if (i is None or pos != 0 or variant["name"] != "Some" or variant["arity"] != 1 or variant["index"] != 1
            or only(q for q in paths if q[1] != "None") != case or not b.reaches(i, j)
            or any(loop_result(b, q) is None for q in paths)
            or b.events[i]["place"] != dict(local=b.events[j]["place"]["local"], projection=[])
            or b.site(i)["callsite"] != b.v[l]["pattern"]["callsite"]
            or b.site(a)["span"] != [key.start, key.stop] or b.site(j) != b.site(a)
            or not erased(b.events[j]["type"]) == erased(b.events[a]["type"]) == b.v[l]["ty"]):
        return
    if extra:
        if not item_field(b, a, j, i, key.name):
            return
    elif b.v[l]["pattern"]["span"] != b.site(a)["span"]:
        return
    return [i, case[4], a, j]


def passage(b, i):
    n = using(b, i)
    if n is None or not noncopy(b.events[n]):
        return
    r = b.events[n]
    l = r["place"]["local"]
    v = b.v[l]
    w = b.events[i]
    k = w["place"]["local"]
    if (not v.get("pattern") or "Desugaring(ForLoop)" not in v["pattern"]["lowering"]
            or r["fields"] or r["place"]["projection"] or v["copy_type"] or v["guard_ref"]
            or w["fields"] or w["unsize_slice"] or w["place"]["projection"] or not b.scratch(k)
            or b.site(n) != b.site(i) or b.v[k]["copy_type"] or b.v[k]["ty"] != v["ty"]):
        return
    a = sole(b, i)
    if a is None or not path_to(b, i, a) or b.definition(a) != i:
        return
    sent = b.events[a]
    if (not noncopy(sent) or sent["op"] != "Call" or sent["ordinal"] != 1
            or sent["place"] != w["place"] or sent["fields"] or sent["type"] != w["type"]
            or not erased(sent["type"]) == erased(r["type"]) == v["ty"]
            or not r["repr"] == w["repr"] == sent["repr"] or r["repr"]["glue"] != v["needs_drop"]):
        return
    c = call(b, a)
    if (ordinary(b, c) and c.written[-2:] == (1, "call") and c.args == {1: a} and c.site == b.site(a)
            and c.block["arguments"] == [b.site(n)] and c.argument(0)
            and list(c.argument(0)[:2]) == b.site(n)["span"]):
        return n, a, l, c


def evidence(b, n, a, l, c):
    for u in b.lines[c.written[8]]:
        m = u.m
        key = binding(b, n, m)
        if not key or not on_site(b, c.result, m) or not (via := item(b, n, key)):
            continue
        glyph = only(v for v in b.lines[m.line] if v.m.role == "fn" and v.m.symbols == m.symbols
                     and c.written[6:8] in b.d.tokens.get(v.m.handle, ())
                     and v.m.endpoints == m.endpoints and v.m.end == m.end and v.m.lane == m.lane)
        if not glyph or glyph.m.words != [c.target(), c.target()]:
            continue
        for fn, dest in destinations(b, c, 1, n):
            if fn != m.symbols[1]:
                continue
            full = "the mutable reference in " if ref_kind(b.v[l]) == "mutable" else ""
            tail = quote(key.name + " to " + dest + ".")
            arrow = u.match("[Mm]ove from " + full + tail, "[Mm]ove from " + tail, context=qualifier(b, n))
            cue = agreement(u, arrow)
            count = len(outcomes(b, b.events[n]["at"][0]))
            number = only(k for k, v in b.d.physical.items() if v == key.line)
            expected = {1: "On each pass, ", 2: "When this iterator yields an item after another ends, "}
            if not number or cue != expected.get(count, f"When the loop on L{number} gets an item, "):
                continue
            for t in b.participants[l]:
                d = t.m
                if (d.binding != key or d.column != key.name or d.handle != m.endpoints[0] or not dot(b, n, d)
                        or d.symbols != (m.symbols[0], "") or d.lane != m.lane):
                    continue
                kind = "resource" if b.events[n]["repr"]["glue"] else "value"
                loss = t.match([quote(f"{key.name}’s {kind} has moved into {fn}."), quote(f"You can’t use {key.name}.")],
                               [quote(f"{key.name} moved into {fn}."), quote("Unusable.")], context=qualifier(b, n))
                if agreement(t, loss) == cue:
                    yield [loss, arrow], [*via, c.result]


def item_calls(b):
    if not b.d.hir["cycle"]:
        return
    for i in b.kind["Assignment"]:
        step = passage(b, i)
        if not step:
            continue
        n, a, l, c = step
        if any(b.rows[q]["rule"] or b.reasons[q] for q in (i, n, a)):
            continue
        proof = only(evidence(b, *step))
        if proof:
            hits, via = proof
            b.record([n, i, a], hits, "current loop item passed by value", via=via, loop_operand=n)
