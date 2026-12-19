"""Several potential loans at a join on one normal edge.

Account for every indexed loan of this place and kind ending on the
edge. A named reference or a formatter has to have its own distinct
statement. The remaining, unnamed loans need exactly as many complete
"possible" statements as there are real issues with a live path and
an inactive path. The copies are interchangeable, never identified
by display order.
"""
from rv3_borrows import formatting_macro
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site, qualifier
from rv3_lending import end_phrases
from rv3_link_branch_ends import unique
from rv3_link_call_ends import continuous, formatting_input
from rv3_link_possible import histories, origin
from rv3_observe import only, quote
from rv3_paths import written_row


def explicit(b, i, m):
    """Resolve the address and operand against this lender binding."""
    q = b.events[i]
    p = q["place"]
    site = b.site(i)
    key = m.binding
    if (q["k"] != "Borrow" or q["fields"] or p["projection"] not in ([], ["deref"])
            or site["macros"] or site["span"] != site["callsite"]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return False
    v = b.v[p["local"]]
    ty = v["ty"]
    if p["projection"]:
        if not v["ref"] or (q["kind"] != "Shared" and v["immutable_ref"]):
            return False
        ty = ty[1:] if v["immutable_ref"] else ty[5:]
    if b.v[q["store"]["local"]]["ty"] != ("&" if q["kind"] == "Shared" else "&mut ") + ty:
        return False
    x, y = site["span"]
    use = only(r for r in b.d.hir["use"] if r[4] == b.owner and x < r[0] < r[1] <= y)
    return (use and use[5:7] == (key.start, key.stop) and use[-1] == key.name
            and only(r for r in b.d.hir["address"] if r[4] == b.owner and r[:2] == (x, y)))


def formatter(b, i, n, t, src, a):
    """The loan established by the macro is present on every history."""
    if not formatting_macro(b, i) or not continuous(b, i, n) or not (c := call(b, n)):
        return
    flow = formatting_input(b, i, a, c)
    if not flow or b.events[c.result]["successor"] != b.events[n]["successor"]:
        return
    stem = "[Tt]he immutable borrow of " + quote(src + " for formatting ends")
    for long, short in end_phrases(b, n):
        hit = t.match(stem + quote(" " + long + "."), stem + quote(short + "."), context=qualifier(b, n))
        if hit and unique(t, hit):
            return hit, [*flow[1], c.result]


def possible(b, n, t, what, count):
    """The same multiplicity and path in both styles, at one pointer."""
    long = "The checker stops tracking a possible " + what + " here."
    short = "A possible " + what + " ends."
    if any(seq.count(("", label)) != count
           for seq, label in zip(t.words, (long, short), strict=True)):
        return
    return t.match([quote(long)] * count, [quote(short)] * count, context=qualifier(b, n))


def group(b, members, t):
    m = t.m
    n = members[0]
    e = b.events[n]
    if (m.role != "dot" or m.endpoints != (m.handle, None) or not m.binding or m.line != m.end
            or not on_site(b, n, m) or any(p for seq in t.words for p, _ in seq)
            or edges(b, e["at"]) != [tuple(e["successor"])]):
        return
    anonymous, others, via = [], [], []
    sources = set()
    for j in members:
        end = b.events[j]
        if (end["loan"] is None or b.rows[j]["rule"] or end["at"] != e["at"]
                or end["successor"] != e["successor"]):
            return
        i = only(q for q in b.kind["Borrow"] if b.events[q]["loan"] == end["loan"])
        if i is None or not (steps := origin(b, i, j)) or not (src := access_name(b, i, m)):
            return
        q = b.events[i]
        form = "immutable" if q["kind"] == "Shared" else "mutable"
        subject = form + " borrow of " + src
        sources.add(subject)
        via.extend(steps)
        if histories(b, i, j):
            if not explicit(b, i, m):
                return
            dest = q["store"]["local"]
            if b.scratch(dest):
                if b.reasons[j]:
                    return
                anonymous.append(j)
                continue
            name = only({label for _, label in anchors(b, dest)})
            if not name or not (hit := possible(b, j, t, subject + " created for " + name, 1)):
                return
        elif support := formatter(b, i, j, t, src, steps[1]):
            hit, flow = support
            via.extend(flow)
        else:
            return
        if b.reasons[j] and not any(hit in b.conclusions[k][1] for k in b.reasons[j]):
            return
        via.append(j)
        others.append(hit)
    if (not anonymous or len(sources) != 1 or len({b.events[j]["loan"] for j in members}) != len(members)
            or any(len({hit[style][0] for hit in others}) != len(others) for style in (1, 2))):
        return
    hit = possible(b, n, t, only(sources), len(anonymous))
    if hit:
        return anonymous, [hit, *others], via


def run(b):
    seen = set()
    for n in b.kind["LoanEnd"]:
        if n in seen or b.rows[n]["rule"] or b.reasons[n]:
            continue
        p = b.events[n]["place"]
        l = p["local"]
        if not b.root(l):
            continue
        targets = [t for t in b.participants[l] if t.m.line == written_row(b, n)
                   and t.m.role == "dot" and "checker stops tracking a possible" in t.m.words[0]]
        if not targets:
            continue
        members = [j for j in b.kind["LoanEnd"] if b.events[j]["place"] == p
                   and written_row(b, j) == written_row(b, n)]
        seen.update(members)
        if len(members) < 2:
            continue
        proof = only(z for t in targets if (z := group(b, members, t)))
        if proof:
            ends, claims, via = proof
            b.record(ends, claims, "possible loans of one place at a common exit", via=via)
