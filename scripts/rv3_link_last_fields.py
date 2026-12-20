"""The last field of a product moves into a consuming call.

The field dot and the arrow must name the same field and call.
Independently verify that the parent has no fields left, including on
every incoming path where an earlier move matters.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import access_name, anchors, field_at, on_site, resolved_use
from rv3_link_branch_products import condition
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_transfers import noncopy, using


def attached(b, n, m):
    if dot(b, n, m):
        return True
    if "/" not in m.lane:
        return False
    # A loop's exit stroke can span the same rows as its body.
    # Resolve the entire nested path from the cycle and inner test.
    a, z = b.site(n)["span"]
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[0] < a < z < h[1])
    if not loop or not on_site(b, n, m) or m.endpoints != (m.handle, None) or m.role != "dot" or m.end != m.line:
        return False
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if" and h[6] == 0
               and loop[0] < h[7] < h[0] < a < z < h[1] <= h[8] < loop[1])
    return (leg and m.lane == f"{loop[5]}.0/{leg[5]}.0" and b.d.on_branch(m) and any(
        s.role == "branch_line" and s.handle == m.handle and s.lane == m.lane and s.line <= m.line <= s.end
        for s, _ in b.d.strokes))


def member(b, n, key):
    e = b.events[n]
    p = e["place"]
    s = b.site(n)
    name = only(e["fields"])
    field = only(p["projection"])
    if (not name or not noncopy(e) or not isinstance(field, dict) or set(field) != {"field"}
            or field_at(b.d.members[key], (field["field"],)) != name
            or s["macros"] or s["span"] != s["callsite"] or key.local != p["local"]):
        return
    h = only(f for f in b.d.hir["field"] if f[4] == b.owner and list(f[:2]) == s["span"])
    if (not h or h[0] != h[6] or not h[7] < h[1] or str(h[-1]) != name or h[2] != h[3]
            or not resolved_use(b, key.local, list(h[6:8]), True)
            or not only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == h[6:8]
                        and u[5:7] == (key.start, key.stop) and u[-1] == key.name)
            or b.source(n) != key.name + "." + name):
        return
    return field["field"], h


def earlier(b, n, t):
    m = t.m
    key = m.binding
    if (not key or not anchored(b, m) or not attached(b, n, m)
            or m.symbols[0].partition("@")[0] != m.column
            or b.d.by_definition.get((key.body, key.start, key.stop)) != key):
        return
    data = member(b, n, key)
    l = key.local
    count = b.v[l].get("product_fields")
    if (not data or not count or not 0 <= data[0] < count or b.v[l]["ref"] or b.v[l]["guard_ref"]
            or b.v[l]["copy_type"] or data[1][6:8] not in b.d.tokens[m.handle]):
        return
    remaining = set(range(count))
    if {p[0] for p in b.d.members[key] if len(p) == 1} != remaining:
        return
    remaining.remove(data[0])
    via = []
    last = n
    while remaining:
        j = only(j for j in b.users[l] if b.events[j]["k"] == "Move" and b.reaches(j, last))
        if j is None or not (prior := member(b, j, key)) or prior[0] not in remaining:
            return
        remaining.remove(prior[0])
        via.append(j)
        last = j
    return data[1], via


def argument(b, result):
    e = b.events[result]
    if e.get("callee") != "std::mem::drop" or e["arity"] != 1 or not e["unit"] or e["type"] != "()":
        return
    c = call(b, result)
    if (not c or c.result != result or c.block["callee"] != e["callee"] or c.block.get("call_source") != "Normal"
            or c.block.get("method") or not c.written or c.written[-1] != "call" or c.written[-2] != 1
            or c.target() != "drop" or set(c.args) != {1} or c.site["macros"]
            or not c.site["span"] == c.site["callsite"] == list(c.written[:2])):
        return
    j = c.args[1]
    a = b.definition(j)
    h = c.argument(0)
    if not h or a is None or sole(b, a) != j or (n := using(b, a)) is None:
        return
    val, w, arg = (b.events[q] for q in (n, a, j))
    l, k = val["place"]["local"], w["place"]["local"]
    s = b.v[k]["source"]
    writer = c.block["arguments"][0]
    if (not noncopy(val) or not noncopy(arg) or not b.root(l) or b.v[k]["copy_type"]
            or b.v[k]["needs_drop"] != w["repr"]["glue"] or arg["op"] != "Call"
            or arg["ordinal"] != 1 or arg["place"] != w["place"] or arg["fields"] or w["fields"]
            or not arg["type"] == w["type"] == val["type"] or erased(w["type"]) != b.v[k]["ty"]
            or not arg["repr"] == w["repr"] == val["repr"] or w["successor"] is not None or w["unsize_slice"]
            or b.site(a) != b.site(n) or b.site(j) != c.site or writer["macros"] or s["macros"]
            or not writer["callsite"] == writer["span"] == b.site(n)["span"] == list(h[:2]) == s["span"] == s["callsite"]
            or not path_to(b, n, j)):
        return
    return n, a, j


def transfer(b, n, j, t, h, cue):
    l = b.events[n]["place"]["local"]
    term = t.m.column + "." + str(h[-1])
    text = "[Mm]" + quote(f"ove from {term} to drop.")
    for mark in b.participants[l]:
        m = mark.m
        if (m.binding != t.m.binding or not attached(b, n, m) or not attached(b, j, m)
                or m.lane != t.m.lane or m.column != term or m.symbols[0] != t.m.symbols[0] + "." + str(h[-1])
                or access_name(b, n, m) != term or (h[7] + 1, h[1]) not in b.d.tokens[m.handle]
                or not condition(b, n, m, cue)):
            continue
        field = clause(mark, cue, text, text)
        if not field:
            continue
        for arrow in b.overlays[0, l]:
            a = arrow.m
            if (a.role != "arrow" or a.line != a.end or a.lane or not on_site(b, n, a)
                    or not on_site(b, j, a) or a.endpoints != (m.handle, None)
                    or a.symbols != (m.symbols[0], "drop") or access_name(b, n, a, 0) != term
                    or not condition(b, n, a, cue)):
                continue
            sent = clause(arrow, cue, text, text)
            if sent:
                yield [sent, field]


def last_fields(b):
    for i in b.kind["CallResult"]:
        path = argument(b, i)
        if not path:
            continue
        n, a, j = path
        l = b.events[n]["place"]["local"]
        for t, name in anchors(b, l):
            origin = earlier(b, n, t)
            if not origin:
                continue
            h, via = origin
            hit = t.match(["all fields moved[.]", quote(f"Neither {name} nor any of its fields can be used as a value.")],
                          [quote(f"all fields moved out of {name}."), "No value left to read[.]"],
                          context=lambda m, seq, k, w: not seq[k+1][0] and condition(b, n, m, seq[k][0]))
            cue = agreement(t, hit)
            if not cue or cue == "On this path, ":
                continue
            field = only(transfer(b, n, j, t, h, cue))
            if field:
                b.record(path, [*field, hit], "last field moved into drop", via=[i, *via])
                break
