"""An explicit reference to a fresh call result or one of its fields.

A temporary with a column has its own borrow receipt. Connect that
column to the application through the function glyph and its inbound
arrow. For a result without drop glue the reference binding itself can
carry the complete receipt. A later end must name the same result and
recipient and remain on the column that made the loan.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import anchors, indefinite, on_site, qualifier, ref_kind
from rv3_inventory import region_points
from rv3_lending import end_phrases
from rv3_link_arguments import temporary
from rv3_link_call_ends import continuous
from rv3_link_initializers import destination
from rv3_link_issuance import unique_path
from rv3_link_payloads import agreement
from rv3_literals import location
from rv3_observe import LEND, only, quote
from rv3_paths import written_row


def component(b, i, c):
    q = b.events[i]
    l = q["place"]["local"]
    path = q["place"]["projection"]
    start, stop = b.site(i)["span"]
    if not start < c.written[0] < c.written[1] <= stop:
        return
    if not path and not q["fields"] and c.written[1] == stop:
        return ""
    if (len(path) != 1 or not isinstance(path[0], dict) or "field" not in path[0]
            or not 0 <= path[0]["field"] < (b.v[l].get("product_fields") or 0)):
        return
    name = only(q["fields"])
    edge = only(r for r in b.d.hir["field"] if r[4] == b.owner and r[0] == c.written[0]
                and r[1] == stop and r[6:8] == c.written[:2])
    if not name or not edge or str(edge[-1]) != name:
        return
    if name.isdecimal():
        slot = int(name)
        if slot == path[0]["field"] and slot < 3:
            return "the " + ("first", "second", "third")[slot] + " field of "
    else:
        return "field " + name + " of "


def fresh(b, i):
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    if (q["loan"] is None or not b.root(k) or q["store"]["projection"] or not b.scratch(l)
            or only(j for j in b.users[l] if b.events[j]["k"] in LEND) != i):
        return
    a = issue_store(b, i)
    maker = only(b.defs[l])
    if (a is None or issued(b, a) != i or b.events[a]["successor"] is not None
            or "activate" in b.raw["loans"][q["loan"]]
            or only(j for j in b.defs[k] if b.events[j]["place"] == q["store"]) != a
            or tuple(q["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))
            or maker is None or b.events[maker]["k"] != "CallResult" or not b.reaches(maker, i)):
        return
    c, result = call(b, maker), b.events[maker]
    v, w = b.v[l], b.v[k]
    pat = w.get("pattern")
    site = b.site(i)
    if (not c or not c.written or not c.target() or c.target() not in c.names()
            or c.block.get("call_source") != "Normal" or result.get("callable") or result["place"]["projection"]
            or erased(result["type"]) != v["ty"] or result["repr"]["glue"] != v["needs_drop"]
            or c.site["macros"] or c.site["span"] != c.site["callsite"] or v["source"]["span"] != c.site["span"]
            or site["macros"] or site["span"] != site["callsite"] or b.site(a) != site
            or not pat or pat["macros"] or pat["span"] != pat["callsite"] or not w["user"] or w["guard_ref"]):
        return
    part = component(b, i, c)
    if part is None or not part and w["ty"] != ("&" if w["immutable_ref"] else "&mut ") + v["ty"]:
        return
    span = tuple(site["span"])
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == span
                and list(h[10:12]) == pat["span"] and h[6] <= h[10] < h[11] < h[0] < h[1] <= h[7])
    if decl and only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == span):
        return c, part, a, decl


def lender(b, i, c, t, path):
    l = b.events[i]["place"]["local"]
    if not b.v[l]["needs_drop"]:
        if not any((b.body, l) in opts for opts in b.d.temp_options.values()):
            yield t, []
        return
    for origin in b.overlays[1, l]:
        m = origin.m
        if (m.role != "arrow" or m.end != m.line or m.lane != t.m.lane or not on_site(b, i, m)
                or not location(b, origin, l, 1) or m.endpoints[0] is not None
                or not only(z for z in b.lines[m.line] if z.m.endpoints == m.endpoints
                            and z.m.symbols == m.symbols and z.m.lane == m.lane and temporary(b, c, z.m))):
            continue
        fn = quote(c.target())
        hit = origin.match("[Tt]his temporary receives the value returned by " + fn + r"\.",
                           "[Tt]his temporary holds " + fn + r"’s result\.", context=qualifier(b, c.result))
        if agreement(origin, hit) != path:
            continue
        for u in b.participants[l]:
            x = u.m
            if (x.endpoints == (m.endpoints[1], None) and x.lane == m.lane
                    and location(b, u, l) and on_site(b, i, x)):
                yield u, [hit]


def start(b, i, c, part, a, decl):
    k = b.events[i]["store"]["local"]
    kind, noun = ref_kind(b.v[k]), indefinite(b.v[k])
    source = part + c.target() + "’s result"
    for t, name in anchors(b, k):
        m = t.m
        if (not destination(b, k, t, decl) or not on_site(b, a, m)
                or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding):
            continue
        got = t.match(quote(f"{name} now holds {noun}."), quote(f"{name} gets {noun}."), context=qualifier(b, a))
        path = agreement(t, got)
        if path in (None, "On this path, ") or not unique_path(b, i, m, path):
            continue
        for u, via in lender(b, i, c, t, path):
            short = quote(f"{source} borrowed for {name} ({kind}).")
            if part.startswith("the "):
                short = "[Tt]" + short[1:]
            hit = u.match(quote(f"{name} receives {noun} to {source}."),
                          short, context=qualifier(b, i))
            if agreement(u, hit) == path:
                yield u, [hit, got, *via], f"{kind} borrow of {source} created for {name}"


def finish(b, i, n, origin, subject):
    e = b.events[n]
    others = [j for j in b.kind["LoanEnd"] if j != n and b.events[j]["loan"] == e["loan"]
              and not b.rows[j]["rule"]]
    if (not continuous(b, i, n) or not (c := call(b, n)) or e["successor"] != b.events[c.result]["successor"]
            or any(written_row(b, j) == written_row(b, n) for j in others)):
        return
    m = origin.m
    stem = "[Tt]he " + quote(subject + " ends")
    for t in b.participants[m.binding.local]:
        z = t.m
        if (z.role != "dot" or z.line != z.end or z.handle != m.handle or z.binding != m.binding
                or z.column != m.column or z.endpoints != m.endpoints or not on_site(b, n, z)):
            continue
        for long, short in end_phrases(b, n):
            hit = t.match(stem + quote(" " + long + "."), stem + quote(short + "."),
                          context=qualifier(b, n, distinguish=bool(others)))
            if agreement(t, hit) not in (None, "On this path, "):
                yield c.result, hit


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or not (creation := fresh(b, i)):
            continue
        proof = only(start(b, i, *creation))
        if not proof:
            continue
        u, hits, subject = proof
        c, _, a, _ = creation
        if not b.reasons[i]:
            b.record([i], hits, "explicit borrow of a fresh call result", via=[c.result, a])
        for n in b.kind["LoanEnd"]:
            if (b.events[n]["loan"] == b.events[i]["loan"] and not b.rows[n]["rule"] and not b.reasons[n]
                    and (ending := only(finish(b, i, n, u, subject)))):
                use, hit = ending
                b.record([n], [hit, *hits], "call-result loan ends on return", via=[i, c.result, a, use])
