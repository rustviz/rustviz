"""A pattern takes a reference to one component of a fresh product.

The compiler projection selects the operand. Read the receipt on the
temporary and the typed acquisition on the recipient. Only a product
without drop glue can put both clauses on the recipient alone.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_contact import anchors, on_site, qualifier
from rv3_inventory import region_points
from rv3_link_initializers import destination
from rv3_link_issuance import unique_path
from rv3_link_o_boxonly import contrary
from rv3_link_o_calltemps import finish
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_literals import literal, location
from rv3_observe import LEND, only, quote
from rv3_products import element
from rv3_receipts import aggregate_phrases
from rv3_transfers import tuple_fields


def component(b, i, p, ty):
    q = b.events[i]
    shape = p.shape
    step = only(q["place"]["projection"])
    if not isinstance(step, dict):
        return
    size = shape["arity"]
    v = b.v[p.local]
    if shape["kind"] == "array":
        idx = step.get("constant_index")
        if (not idx or idx["min_length"] != size or idx["from_end"] or q["fields"]
                or v["ty"] != f"[{ty}; {size}]"):
            return
        pos = idx["offset"]
    else:
        pos = step.get("field")
        if pos is None or not 0 <= pos < size or v.get("product_fields") != size:
            return
        if shape["kind"] == "tuple":
            if (q["fields"] != [str(pos)]
                    or any(p.members[k-1][1] >= p.members[k][0] for k in range(1, size))):
                return
            if size == 2:
                fields = tuple_fields(v["ty"])
                if not fields or fields[pos] != ty:
                    return
            elif (size < 3 or len(p.operands) != size or v["ty"] != "(" + ", ".join(
                    erased(b.events[p.operands[k]]["type"]) for k in range(size)) + ")"):
                return
        elif shape["kind"] != "struct" or q["fields"] != [shape["fields"][pos]]:
            return
    if pos in p.operands:
        if erased(b.events[p.operands[pos]]["type"]) != ty:
            return
    elif shape["kind"] != "tuple" or size != 2 or pos not in shape["constants"]:
        return
    return element(shape, pos, p.noun)


def pattern(b, i):
    q = b.events[i]
    l, s = q["place"]["local"], q["store"]["local"]
    if (q["loan"] is None or q["kind"] != "Shared" or q["store"]["projection"]
            or not b.scratch(l) or not b.root(s) or not q["place"]["projection"]):
        return
    a, j = issue_store(b, i), only(b.defs[l])
    if (a is None or issued(b, a) != i or only(b.peers(q["at"], LEND)) != i
            or only(b.defs[s]) != a or j is None or not (p := literal(b, j)) or not b.reaches(j, i)
            or b.raw["loans"][q["loan"]].get("activate") is not None
            or tuple(q["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))
            or contrary(b, i)):
        return
    v, w = b.v[l], b.v[s]
    write = b.events[a]
    given, taken, pat = b.site(j), b.site(i), w.get("pattern")
    if (not w["ref"] or not w["immutable_ref"] or not w["copy_type"] or not w["ty"].startswith("&")
            or not w["user"] or w["guard_ref"] or not pat or write["auto_ref"]
            or erased(write["type"]) != w["ty"] or write["successor"] is not None
            or b.events[j]["repr"]["glue"] != v["needs_drop"] or b.events[j]["successor"] is not None
            or taken != w["source"] or taken != b.site(a) or given != v["source"]
            or any(site["macros"] or site["span"] != site["callsite"] for site in (given, taken, pat))):
        return
    x, z = taken["span"]
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == tuple(given["span"])
                and h[10:12] == tuple(pat["span"]) and h[6] <= h[10] <= x < z <= h[11] < h[0] < h[1] <= h[7])
    field = component(b, i, p, w["ty"][1:])
    if decl and field:
        return p, a, decl, field


def lenders(b, i, p, t, path):
    if not b.v[p.local]["needs_drop"]:
        if not any((b.body, p.local) in choices for choices in b.d.temp_options.values()):
            yield t, []
        return
    for u in b.participants[p.local]:
        m = u.m
        if (not location(b, u, p.local) or m.endpoints != (m.handle, None)
                or (m.binding.start, m.binding.stop) != tuple(b.site(p.event)["span"])
                or m.lane != t.m.lane or not on_site(b, p.event, m) or not on_site(b, i, m)):
            continue
        for full, short, via in aggregate_phrases(b, p.event, p.operands):
            if via:
                continue
            hit = u.match("[Tt]his temporary " + quote(full + "."), "[Tt]his temporary " + quote(short + "."),
                          context=qualifier(b, p.event))
            if agreement(u, hit) == path:
                yield u, [hit]


def starts(b, i, p, a, decl, field):
    s = b.events[i]["store"]["local"]
    for t, name in anchors(b, s):
        m = t.m
        if not destination(b, s, t, decl) or not on_site(b, a, m):
            continue
        key = m.binding
        proof = binding(b, key, s)
        if (not proof or proof[-1] != "ref" or key not in b.d.declared[m.handle]
                or (key.start, key.stop) not in b.d.tokens[m.handle]
                or not b.site(i)["span"][0] <= key.start < key.stop == b.site(i)["span"][1]):
            continue
        got = t.match(quote(name + " now holds an immutable reference."),
                      quote(name + " gets an immutable reference."), context=qualifier(b, a))
        path = agreement(t, got)
        if path in (None, "On this path, ") or not unique_path(b, i, m, path):
            continue
        for u, extra in lenders(b, i, p, t, path):
            short = quote(field + f" borrowed for {name} (immutable).")
            if field.startswith("the "):
                short = "[Tt]" + short[1:]
            hit = u.match(quote(f"{name} receives an immutable reference to {field}."),
                          short, context=qualifier(b, i))
            if agreement(u, hit) == path:
                yield u, [hit, got, *extra], f"immutable borrow of {field} created for {name}"


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or not (creation := pattern(b, i)):
            continue
        found = only(starts(b, i, *creation))
        if not found:
            continue
        u, hits, subject = found
        p, a, decl, field = creation
        via = [p.event, *p.operands.values(), a]
        if not b.reasons[i]:
            b.record([i], hits, "pattern borrows a temporary component", via=via)
        for n in b.kind["LoanEnd"]:
            if (b.events[n]["loan"] == b.events[i]["loan"] and not b.rows[n]["rule"] and not b.reasons[n]
                    and not contrary(b, n) and (end := only(finish(b, i, n, u, subject)))):
                use, hit = end
                b.record([n], [hit, *hits], "temporary component loan ends on return", via=[i, *via, use])
