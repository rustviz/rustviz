"""A borrow and its immediate immutable reborrow end on one call return.

The second Ref reads through the first Ref's single-use scratch local.
Require both region exits even when a separate statement of the second
end is exempt. Claim only the first end, plus an explicit raw-pointer
borrow start when both parts of that receipt are present.
"""
from rv3_borrows import issued, issue_store, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, on_site, qualifier, resolved_use
from rv3_departures import routes
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision, unique
from rv3_link_call_ends import continuous
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_o_testends import denotation
from rv3_link_shared import retires
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes, written_row


def pair(b, i):
    q = b.events[i]
    l = q["place"]["local"]
    s = q["store"]["local"]
    if (q["kind"] != "Shared" or b.rows[i]["rule"] or not b.root(l) or not q["place"]["projection"]
            or q["place"]["projection"][0] != "deref" or q["store"]["projection"] or not b.scratch(s)
            or not b.v[s]["immutable_ref"] or not b.v[s]["copy_type"]):
        return
    site = b.site(i)
    if (site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == tuple(site["span"]))):
        return
    a = issue_store(b, i)
    u = only(b.users[s])
    if (a is None or b.site(a) != site or issued(b, a) != i or only(b.defs[s]) != a
            or u is None or b.events[u]["k"] != "Borrow" or not b.reaches(a, u)):
        return
    r = b.events[u]
    t = r["store"]["local"]
    j = issue_store(b, u)
    if (r["kind"] != "Shared" or r["loan"] is not None or r["region"] == q["region"]
            or r["at"] != [q["at"][0], q["at"][1] + 1] or b.site(u) != site
            or r["place"] != dict(local=s, projection=["deref"]) or r["fields"]
            or t in (s, l) or r["store"]["projection"] or b.v[t]["ty"] != b.v[s]["ty"]
            or j is None or b.site(j) != site or issued(b, j) != u
            or b.events[a]["auto_ref"] != b.events[j]["auto_ref"]):
        return
    return a, u, j


def identify(b, i, m):
    q = b.events[i]
    l = q["place"]["local"]
    ty = b.v[l]["ty"]
    raw = q["loan"] is None
    if raw or q["place"]["projection"] == ["deref", "deref"]:
        # These projections have no named fields. Resolve the HIR use
        # and check the pointer/Box layers against the compiler type.
        steps = q["place"]["projection"]
        target = b.v[q["store"]["local"]]["ty"]
        if raw:
            if (steps != ["deref"] or not ty.startswith("*const ") or b.v[l]["ref"]
                    or target != "&" + ty.removeprefix("*const ")):
                return
        elif (not b.v[l]["ref"] or not ty.startswith("&mut std::boxed::Box<") or not ty.endswith(">")
              or target != "&" + ty.removeprefix("&mut std::boxed::Box<")[:-1]):
            return
        x, y = b.site(i)["span"]
        key = m.binding
        if not binding(b, key, l) or q["fields"] or m.column != key.name:
            return
        use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] <= y
                   and h[5:7] == (key.start, key.stop) and h[-1] == key.name)
        label = "*" * len(steps) + m.column
        if use and resolved_use(b, l, list(use[:2]), True) and access_name(b, i, m) == label:
            return label
    elif b.v[l]["ref"] and not b.v[l]["immutable_ref"]:
        return denotation(b, i, m)


def exit_call(b, i, u, n):
    e = b.events[n]
    c = call(b, n)
    if (not c or not c.block["real"] or c.block["cleanup"] or not c.block["checked"]
            or c.block["targets"] != c.block["checked_targets"]
            or edges(b, e["at"]) != [tuple(e["successor"])] or b.site(c.result) != b.site(n)
            or retires(b, i, c) != n or not continuous(b, i, n)):
        return
    x = retires(b, u, c)
    if x is None or not continuous(b, u, x) or b.site(x) != b.site(n):
        return
    if mac := macro_call(b, n):
        if mac[1] != "println" or c.block["callee"] != "std::io::_print":
            return
    elif (not c.written or c.target() not in c.names() or c.written[:2] != tuple(b.site(n)["callsite"])
          or c.block.get("call_source") != "Normal"):
        return
    return c, x


def receipt(b, i, n, c):
    q = b.events[i]
    l = q["place"]["local"]
    # Two loans of the same place on one call row need separate holder
    # qualifications. A bare lender and call cannot distinguish them.
    if only(j for j in b.kind["LoanEnd"] if b.events[j]["place"] == q["place"]
            and not b.rows[j]["rule"] and written_row(b, j) == written_row(b, n)) != n:
        return
    cases = outcomes(b, b.events[n]["at"][0])
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or not m.hit or m.endpoints != (m.handle, None)
                or m.lane != b.d.stroke_lanes.get(m.id, "") or not b.d.on_branch(m)
                or not routes(b.d, b.raw).lane(m, b.site(n)["callsite"]) or not (src := identify(b, i, m))):
            continue
        steps = []
        if m.lane:
            case = only(cases)
            if not case or case[0] != "bool" or not selection(b, case):
                continue
            test = decision(b, *case[2:4])
            if not test or test[0] != case:
                continue
            steps = test[1]
        elif cases:
            continue
        rows = {}
        if not on_site(b, n, m):
            if (m.lane or not c.written or c.written[2] != written_row(b, n)
                    or not c.written[2] < m.line == c.written[3]
                    or not c.written[0] < b.site(i)["span"][0] < b.site(i)["span"][1] < c.written[1]):
                continue
            rows[m.line] = "closing row of the call that retires both borrows"
        stem = "[Tt]he " + quote("immutable borrow of " + src + " and its immutable reborrow end")
        for full, brief in end_phrases(b, n):
            hit = t.match(stem + quote(" " + full + "."), stem + quote(brief + "."), context=qualifier(b, n))
            if not hit or not unique(t, hit):
                continue
            if t.words[0][hit[1][0]][0] == "On this path, ":
                continue
            heads = {seq[0][0] for seq in t.words}
            if m.lane and (len(heads) != 1 or not (h := only(heads)) or h == "On this path, "
                           or not check_path(b, n, m, h)):
                continue
            if q["loan"] is None:
                start = t.match(quote("The immutable borrow of " + src + " starts here."),
                                quote(src + " borrowed (immutable)."), context=qualifier(b, i))
                if (not start or not unique(t, start) or not on_site(b, i, m)
                        or any(before[0] + 1 != after[0] for before, after in zip(start[1:], hit[1:], strict=True))):
                    continue
                yield [start, hit], steps, rows
            else:
                yield [hit], steps, rows


def run(b):
    for i in b.kind["Borrow"]:
        if not (proof := pair(b, i)):
            continue
        a, u, j = proof
        q = b.events[i]
        for n in b.kind["LoanEnd"]:
            e = b.events[n]
            if (b.reasons[n] or b.rows[n]["rule"] or e["place"] != q["place"]
                    or e["loan"] != q["loan"] or not (end := exit_call(b, i, u, n))):
                continue
            c, x = end
            if not (result := only(receipt(b, i, n, c))):
                continue
            hits, steps, rows = result
            via = [a, u, j, x, c.result, *steps]
            if q["loan"] is None and not b.reasons[i]:
                b.record([i, n], hits, "raw pointer borrow starts and ends with its immediate reborrow",
                         via=via, rows=rows)
            elif q["loan"] is not None:
                b.record([n], hits, "shared borrow and its immediate reborrow end together on return",
                         via=[i, *via], rows=rows)
