"""Loans of freshly constructed values with one named recipient.

An aggregate can have a labelled temporary column, or (when it has no
glue) its whole loan can be on the reference binding. A by-ref pattern
can instead borrow a result or one of its fields. Require the actual
definition, issue, binding and both receipts before reading any end.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import anchors, indefinite, on_site, qualifier, ref_kind, resolved_use
from rv3_end_origins import switch
from rv3_inventory import region_points
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision, heading
from rv3_link_call_ends import continuous
from rv3_link_initializers import destination
from rv3_link_issuance import unique_path
from rv3_link_o_calltemps import fresh, lender, start
from rv3_link_o_projections import binding
from rv3_link_parameter_patterns import binding as pattern_key
from rv3_link_payloads import agreement
from rv3_literals import location
from rv3_observe import LEND, only, quote
from rv3_paths import joint, outcomes, written_row


def source(b, i):
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    if (q["loan"] is None or not b.root(k) or q["store"]["projection"] or not b.scratch(l)
            or only(j for j in b.users[l] if b.events[j]["k"] in LEND) != i):
        return
    a = issue_store(b, i)
    f = only(b.defs[l])
    if (a is None or issued(b, a) != i or b.events[a]["successor"] is not None
            or any(j != a and b.events[j]["place"]["projection"][:1] != ["deref"] for j in b.defs[k])
            or b.events[a]["auto_ref"] or b.site(a) != b.site(i) or "activate" in b.raw["loans"][q["loan"]]
            or tuple(q["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))
            or f is None or not b.reaches(f, i)):
        return
    w, v, x = b.events[f], b.v[l], b.v[k]
    pat = x.get("pattern")
    if (not x["user"] or x["guard_ref"] or x["arg"] or not pat or pat["macros"] or pat["callsite"] != pat["span"]
            or w["place"]["projection"] or w["place"]["local"] != l or erased(w["type"]) != v["ty"]
            or w["repr"]["glue"] != v["needs_drop"] or b.site(f)["span"] != v["source"]["span"]
            or any(site["span"] != site["callsite"] or site["macros"] for site in (b.site(f), b.site(i)))):
        return
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and list(h[10:12]) == pat["span"]
                and h[6] <= h[10] < h[11] < h[0] < h[1] <= h[7])
    if not decl:
        return
    made = tuple(b.site(f)["span"])
    site = tuple(b.site(i)["span"])
    pos = q["place"]["projection"]
    if not pos and (q["fields"] or x["ty"] != ("&" if x["immutable_ref"] else "&mut ") + v["ty"]):
        return
    c = None
    via = [f, a]
    if w["k"] == "CallResult":
        c = call(b, f)
        if (not c or not c.written or not c.target() or c.target() not in c.names() or w["callable"]
                or c.block.get("call_source") != "Normal" or c.written[:2] != made or made != decl[:2]
                or not decl[10] <= site[0] < site[1] <= decl[11] or not pattern_key(b, k, b.site(i))):
            return
        src = c.target() + "’s result"
        if pos:
            name = only(q["fields"])
            if (not name or len(pos) != 1 or not isinstance(pos[0], dict) or "field" not in pos[0]
                    or not 0 <= pos[0]["field"] < (v.get("product_fields") or 0)):
                return
            if name.isdecimal():
                idx = pos[0]["field"]
                if str(idx) != name or idx > 2 or not v["ty"].startswith("("):
                    return
                src = "the " + ("first", "second", "third")[idx] + " field of " + src
            else:
                src = "field " + name + " of " + src
    elif (w["k"] == "Assignment" and w["successor"] is None and decl[:2] == site
          and only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == site)
          and site[0] < made[0] < made[1] <= site[1]):
        agg = w.get("aggregate")
        if pos:
            name = only(q["fields"])
            if (w["op"] != "Aggregate" or not agg or agg["kind"] != "tuple" or name not in ("0", "1", "2")
                    or pos != [{"field": int(name)}] or not int(name) < agg["arity"] == v.get("product_fields")
                    or not only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[:2] == made
                                and h[6:] == ("tuple", agg["arity"]))
                    or not only(h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == made
                                and h[:2] == (made[0], site[1]) and str(h[-1]) == name)):
                return
            src = "the " + ("first", "second", "third")[int(name)] + " field of a temporary tuple"
        elif made[1] != site[1]:
            return
        elif w["op"] == "Aggregate" and agg and agg["kind"] in ("struct", "enum"):
            product = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[:2] == made)
            ctor = only(h for h in b.d.hir["application"] if h[4] == b.owner and h[:2] == made)
            if (not agg["arity"] or len(agg["fields"]) != agg["arity"] or not agg["name"]
                    or agg["adt"] != v["ty"].partition("<")[0].split("::")[-1]
                    or agg["kind"] == "struct" and (agg["adt"] != agg["name"] or agg["variant"] != 0)
                    or not (product and product[6:] == ("struct", agg["arity"])
                            or ctor and ctor[-2:] == (agg["arity"], "call"))):
                return
            src = "a temporary value"
        elif w["op"] == "Ref" and v["immutable_ref"]:
            j = issued(b, f)
            if j is None or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == made):
                return
            inner = b.events[j]
            p = inner["place"]
            root = p["local"]
            if (p["projection"] or inner["store"] != w["place"] or not b.root(root)
                    or v["ty"] != "&" + b.v[root]["ty"] or not resolved_use(b, root, list(made), False)):
                return
            label = only({name for _, name in anchors(b, root)})
            if not label:
                return
            via.append(j)
            src = "the temporary reference to " + label
        else:
            return
    else:
        return
    return c, src, decl, via


def dots(b, i, t):
    l = b.events[i]["place"]["local"]
    options = [h for h, opts in b.d.temp_options.items() if (b.body, l) in opts]
    if not b.v[l]["needs_drop"]:
        if not options:
            yield t, []
        return
    handle = only(options)
    if not handle or b.d.temp_options[handle] != {(b.body, l)}:
        return
    for u in b.participants[l]:
        m = u.m
        if (m.handle == handle and location(b, u, l) and m.endpoints == (handle, None)
                and m.lane == t.m.lane and on_site(b, i, m)
                and [m.binding.start, m.binding.stop] == b.v[l]["source"]["span"]):
            yield u, []


def opening(b, i, c, src, decl, via):
    k = b.events[i]["store"]["local"]
    v = b.v[k]
    kind, noun = ref_kind(v), indefinite(v)
    for t, name in anchors(b, k):
        m = t.m
        if not destination(b, k, t, decl) or not on_site(b, i, m):
            continue
        token = binding(b, m.binding, k)
        if not token or token[-1] != ("ref" if v["immutable_ref"] else "mutref"):
            continue
        got = t.match(quote(f"{name} now holds {noun}."), quote(f"{name} gets {noun}."), context=qualifier(b, via[1]))
        path = agreement(t, got)
        if path in (None, "On this path, ") or not unique_path(b, i, m, path):
            continue
        origins = lender(b, i, c, t, path) if c else dots(b, i, t)
        for u, extra in origins:
            short = quote(f"{src} borrowed for {name} ({kind}).")
            if src.startswith("the "):
                short = "[Tt]" + short[1:]
            hit = u.match(quote(f"{name} receives {noun} to {src}."), short, context=qualifier(b, i))
            if agreement(u, hit) == path:
                yield u, [hit, got, *extra], f"{kind} borrow of {src} created for {name}"


def closed(b, i, n, origin, subject):
    e = b.events[n]
    if not continuous(b, i, n) or b.blocks[e["successor"][0]]["cleanup"]:
        return
    others = [j for j in b.kind["LoanEnd"] if j != n and b.events[j]["loan"] == e["loan"] and not b.rows[j]["rule"]]
    gate = switch(b, n)
    via = []
    cases = outcomes(b, e["successor" if gate else "at"][0]) if gate or others else []
    for case in cases:
        k, z = case[2:4]
        block = b.blocks[k]
        test = decision(b, k, z)
        if (not block["checked"] or block["checked_targets"] != block["targets"] or [z, 0] not in block["targets"]
                or not test or test[0] != case):
            return
        via.extend(test[1])
    if gate:
        if not any(case[2:4] == (e["at"][0], e["successor"][0]) for case in cases):
            return
        context = heading(b, n)
        phrases = [("here", "")]
    else:
        if any(written_row(b, j) == written_row(b, n) for j in others):
            return
        phrases = list(end_phrases(b, n))
        if ("here", "") not in phrases:
            use = call(b, n)
            if not use or not phrases or b.events[use.result]["successor"] != e["successor"]:
                return
            via.append(use.result)
            if subject.startswith("mutable borrow of the temporary reference to "):
                # A reference stored *through* this loan can change
                # independently of the holder. Do not name its old
                # referent at an end after such a write.
                if len(b.defs[b.events[i]["store"]["local"]]) != 1:
                    return
                if ("when the call in println! returns", " on return in println!") in phrases:
                    phrases.append(("here", ""))
        context = qualifier(b, n, distinguish=bool(others))
    m = origin.m
    for t in b.participants[m.binding.local]:
        z = t.m
        if (z.role != "dot" or z.end != z.line or z.binding != m.binding or z.handle != m.handle
                or z.column != m.column or z.endpoints != m.endpoints or not on_site(b, n, z)):
            continue
        for long, short in phrases:
            stem = "[Tt]he " + quote(subject + " ends")
            hit = t.match(stem + quote(" " + long + "."), stem + quote(short + "."), context=context)
            path = agreement(t, hit)
            if path in (None, "On this path, "):
                continue
            if len(cases) > 1:
                # Do not let the last test alone identify a compound leg.
                parts = path.removeprefix("When ").removesuffix(", ").split(" and ")
                edge = (e["at"][0], e["successor"][0]) if gate else None
                if not path.startswith("When ") or len(parts) != len(cases) or not joint(b, cases, parts, edge=edge):
                    continue
            yield hit, via


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"]:
            continue
        if context := source(b, i):
            _, _, _, via = context
            proof = only(opening(b, i, *context))
            reason = "reference to a fresh temporary"
        elif (context := fresh(b, i)):
            c, _, a, _ = context
            via = [c.result, a]
            proof = only(start(b, i, *context))
            reason = None
        else:
            continue
        if not proof:
            continue
        u, hits, label = proof
        if reason and not b.reasons[i]:
            b.record([i], hits, reason, via=via)
        for n in b.kind["LoanEnd"]:
            if (b.events[n]["loan"] != b.events[i]["loan"] or b.rows[n]["rule"] or b.reasons[n]):
                continue
            if reason is None and not switch(b, n) and ("here", "") not in end_phrases(b, n):
                continue
            if result := only(closed(b, i, n, u, label)):
                end, steps = result
                if agreement(u, hits[0]) == "On each pass, " and agreement(b.by_target[end[0]], end) != "On each pass, ":
                    continue
                b.record([n], [end, *hits], "end of a named temporary loan", via=[i, *via, *steps])
