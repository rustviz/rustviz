"""Explicit borrows of temporary results in compound initializers.

Require the function glyph and the receipt at an exact temporary
column. The same column can describe the borrow or say which binding
receives it. In the latter case require that binding's own receipt,
including the end of a multiline let. A join can keep tracking this
loan even though a different initializer reached the join.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import anchors, indefinite, on_site, qualifier, ref_kind
from rv3_inventory import region_points
from rv3_link_arguments import temporary
from rv3_link_initializers import destination
from rv3_link_issuance import reference, unique_path
from rv3_link_o_alternatives import possible
from rv3_link_o_boxonly import contrary
from rv3_link_o_calltemps import component, finish
from rv3_link_payloads import agreement
from rv3_link_possible import histories, origin
from rv3_literals import location
from rv3_observe import LEND, only, quote
from rv3_paths import written_row


def source(b, i):
    q = b.events[i]
    l = q["place"]["local"]
    k = q["store"]["local"]
    if (q["loan"] is None or q["store"]["projection"] or not b.scratch(l)
            or not b.v[l]["needs_drop"] or only(j for j in b.users[l] if b.events[j]["k"] in LEND) != i):
        return
    a = issue_store(b, i)
    f = only(b.defs[l])
    if (a is None or issued(b, a) != i or b.events[a]["successor"] is not None
            or b.site(a) != b.site(i) or "activate" in b.raw["loans"][q["loan"]]
            or tuple(q["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))
            or f is None or b.events[f]["k"] != "CallResult" or not b.reaches(f, i)):
        return
    c = call(b, f)
    result = b.events[f]
    site = b.site(i)
    if (not c or not c.written or not c.target() or c.target() not in c.names()
            or result["place"]["projection"] or not result["repr"]["glue"] or result.get("callable")
            or erased(result["type"]) != b.v[l]["ty"] or c.block["call_source"] != "Normal"
            or site["macros"] or site["span"] != site["callsite"] or c.site["macros"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == site["span"])):
        return
    part = component(b, i, c)
    if part is None or contrary(b, i) or not part and b.v[k]["ty"] != ("&" if q["kind"] == "Shared" else "&mut ") + b.v[l]["ty"]:
        return
    if not b.root(k) and reference(b, i) != a:
        return
    return c, a, part + c.target() + "’s result"


def recipient(b, i, a, t, path):
    k = b.events[i]["store"]["local"]
    v = b.v[k]
    pat = v.get("pattern")
    if (not v["user"] or v["guard_ref"] or not pat or pat["macros"]
            or pat["span"] != pat["callsite"] or len(b.defs[k]) < 2):
        return
    x, y = b.site(i)["span"]
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[0] < x < y < h[1]
                and list(h[10:12]) == pat["span"] and h[6] <= h[10] < h[11] < h[0] < h[1] <= h[7])
    if not decl or not path:
        return
    for u, name in anchors(b, k):
        m = u.m
        if (m.lane != t.m.lane or not destination(b, k, u, decl) or not on_site(b, a, m)
                or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding):
            continue
        staged = decl[9] > m.line
        timing = ""
        if staged:
            row = only(n for n, physical in b.d.physical.items() if physical == decl[9])
            if not row:
                continue
            timing = " once the let ends on L" + str(row)
        elif decl[9] != m.line:
            continue
        tail = indefinite(v) + timing
        held = name + (" holds " if staged else " now holds ") + tail + "."
        hit = u.match(quote(held), quote(name + " gets " + tail + "."), context=qualifier(b, a))
        if agreement(u, hit) == path:
            yield name, hit, timing


def start(b, i, c, a, src):
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    kind = ref_kind(b.v[k])
    subject = kind + " borrow of " + src
    x, y = b.site(i)["span"]
    # A branch-specific dot can be fed by an unbranched arrow with
    # a proven heading. Multiline arms still need their physical lane.
    legs = {part for (owner, part), leg in b.d.legs.items() if owner == b.owner
            and leg[0] <= x < y <= leg[1] and leg[2] < leg[3]}
    for arrow in b.overlays[1, l]:
        m = arrow.m
        if (not location(b, arrow, l, 1) or m.endpoints[0] or not on_site(b, c.result, m)
                or not only(z for z in b.lines[m.line] if z.m.endpoints == m.endpoints
                            and z.m.lane == m.lane and z.m.symbols == m.symbols and temporary(b, c, z.m))):
            continue
        fn = quote(c.target())
        made = arrow.match("[Tt]his temporary receives the value returned by " + fn + r"\.",
                           "[Tt]his temporary holds " + fn + r"’s result\.", context=qualifier(b, c.result))
        path = agreement(arrow, made)
        if path in (None, "On this path, "):
            continue
        for t in b.participants[l]:
            z = t.m
            if (not location(b, t, l) or z.endpoints != (m.endpoints[1], None)
                    or not on_site(b, i, z) or not unique_path(b, i, z, path)
                    or not legs.issubset(z.lane.split("/")) or z.lane != m.lane and (not path or m.lane)):
                continue
            via = [made]
            short = quote(src + " borrowed")
            if src.startswith("the "):
                short = "[Tt]" + short[1:]
            label = subject
            if b.root(k):
                recv = only(recipient(b, i, a, t, path))
                if not recv:
                    continue
                name, got, timing = recv
                via.append(got)
                long = quote(name + " receives " + indefinite(b.v[k]) + " to " + src + timing + ".")
                short += quote(" for " + name)
                label += " created for " + name
            else:
                long = "[Tt]he " + quote(subject + " starts here.")
            hit = t.match(long, short + quote(" (" + kind + ")."), context=qualifier(b, i))
            if agreement(t, hit) == path:
                yield t, [hit, *via], label


def joined(b, i, n, t, subject):
    e = b.events[n]
    if (not origin(b, i, n) or edges(b, e["at"]) != [tuple(e["successor"])]
            or not histories(b, i, n)
            or any(j != n and b.events[j]["loan"] == e["loan"] and written_row(b, j) == written_row(b, n)
                   for j in b.kind["LoanEnd"])):
        return
    l = e["place"]["local"]
    for u in b.participants[l]:
        m = u.m
        if (location(b, u, l) and m.endpoints == t.m.endpoints and m.binding == t.m.binding
                and m.column == t.m.column and on_site(b, n, m) and not m.lane
                and (hit := possible(b, n, u, subject, 1))):
            yield hit


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (proof := source(b, i)):
            continue
        c, a, src = proof
        issue = only(start(b, i, c, a, src))
        if not issue:
            continue
        t, hits, subject = issue
        b.record([i], hits, "explicit borrow on a temporary result column", via=[c.result, a])
        for n in b.kind["LoanEnd"]:
            if (b.events[n]["loan"] != b.events[i]["loan"] or b.rows[n]["rule"] or b.reasons[n]
                    or contrary(b, n)):
                continue
            if last := only(joined(b, i, n, t, subject)):
                b.record([n], [last, *hits], "possible end of temporary result loan", via=[i, a, c.result])
            elif ending := only(finish(b, i, n, t, subject)):
                use, hit = ending
                b.record([n], [hit, *hits], "temporary result loan ends on return", via=[i, a, c.result, use])
