"""Follow a returned reference through named fields, tuples and variants.

A field arrow can witness a loan and the delivery of that member.
Only the product reader can assemble the parent once its other
members, including constants, have separate evidence.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import access_name, column, on_site, qualifier, resolved_use
from rv3_inventory import region_points
from rv3_link_call_refs import reborrow, returned
from rv3_link_consumed import once, passage
from rv3_link_disjoint import projection
from rv3_link_issuance import reference
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import check_path, written_row
from rv3_receipts import inputs


def carried(b, i, n, maker, parents):
    """Require a path of unique typed operands up to this body's _0."""
    if b.body != b.owner or b.raw["kind"] not in ("Fn", "AssocFn"):
        return
    chain = []
    for put in (i, *reversed(parents)):
        w = b.events[put]
        e = b.events[n]
        d = b.events[maker]
        if (e["k"] != "Move" or not e["move_out"] or e["fields"]
                or e["type"] != d["type"] or e["place"] != d["place"]
                or e["copy_type"] != b.v[e["place"]["local"]]["copy_type"]
                or sole(b, maker) != n or b.definition(n) != maker or not path_to(b, maker, n)
                or e["at"] != w["at"] or w["place"]["projection"] or w["fields"]
                or b.site(n) != b.site(put) or member(b, put, n) != tuple(b.site(maker)["span"])):
            return
        agg = w["aggregate"]
        if agg["kind"] == "struct" and (agg["name"] != agg["adt"] or agg["variant"] != 0):
            return
        if agg["kind"] == "enum":
            tag = agg["adt"], agg["name"], agg["variant"]
            if tag not in (("Option", "Some", 1), ("Result", "Ok", 0), ("Result", "Err", 1)):
                return
            if not w["type"].startswith("std::" + agg["adt"].lower() + "::" + agg["adt"] + "<"):
                return
        chain.extend((n, put))
        if put == (parents[0] if parents else i):
            x, y = b.site(put)["span"]
            if (w["place"]["local"] == 0 and only(
                    h for h in b.d.hir["body"] if h[4] == b.body and h[0] <= x < y <= h[1])):
                return chain
            return
        maker = put
        n = sole(b, maker)
        if n is None:
            return


def copied_container(b, i, n, maker, parents):
    """A Move of a private Copy tuple is not a move from a binding.

    Check this case only for a product of references. The recursive
    reader still needs every individual member and literal.
    """
    if not b.events[n]["copy_type"] or not carried(b, i, n, maker, parents):
        return False
    parts = inputs(b, maker)
    return bool(parts) and all((k := b.definition(q)) is not None and b.events[k]["op"] == "Ref"
                               and carried(b, maker, q, k, parents + (i,)) for q in parts.values())


def literal(b, i, pos, goal):
    """A returned tuple literal whose Brief starts with 'The'."""
    w = b.events[i]
    span = tuple(b.site(i)["span"])
    agg = w["aggregate"]
    if (agg["kind"] != "tuple" or not goal.startswith("the ") or not inputs(b, i)
            or pos not in agg["constants"] or not 0 <= pos < agg["arity"]
            or b.site(i)["macros"] or tuple(b.site(i)["callsite"]) != span):
        return
    app = only(h for h in b.d.hir["product_expr"] if h[:2] == span and h[4] == b.owner
               and h[6:] == ("tuple", agg["arity"]))
    if not app:
        return
    part = only(h for h in b.d.hir["member_expr"] if h[4:7] == (*app[4:6], pos))
    if not part or not only(h for h in b.d.hir["literal"] if h[:5] == part[:5]):
        return
    for t in b.lines[written_row(b, i)]:
        m = t.m
        if (m.role != "arrow" or m.endpoints != (None, None) or m.symbols != ("return", "caller")
                or m.binding or m.column or m.end != m.line or not on_site(b, i, m)):
            continue
        hit = t.match(quote("A constant goes into " + goal + "."),
                      quote("T" + goal[1:] + " receives a constant."), context=qualifier(b, i))
        if agreement(t, hit) == "":
            yield hit


def invoked(b, result):
    """A no-argument FnOnce call also has an actual receiver and unit pack."""
    c = call(b, result)
    if (not c or c.result != result or not c.written or c.written[-2:] != (0, "call")
            or 1 not in c.args or c.written[2] != c.written[3]):
        return
    stage = b.definition(c.args[1])
    consumed = passage(b, stage) if stage is not None else None
    if not consumed:
        return
    n, a, l, called = consumed
    proof = once(b, c, n, a)
    if (called.result != result or not proof or b.events[proof[1][0]]["type"] != "()"
            or not b.events[proof[1][1]]["copy_type"]):
        return
    return c, l, [n, stage, a, *proof[1]]


def exact(b, m, l, span):
    key = b.binding(m, m.endpoints[0])
    label = column(b, l, m, 0)
    if (key and label and m.symbols[0].split("@")[0] == label
            and b.d.by_definition.get((b.body, key.start, key.stop)) == key
            and resolved_use(b, l, list(span), True) and only(
                h for h in b.d.hir["use"] if h[:2] == tuple(span) and h[4:7] == (b.owner, key.start, key.stop)
                and h[-1] == key.name)):
        return label


def result(b, j, maker, l):
    k = only(b.defs[l])
    if k is None or b.events[k]["k"] != "CallResult":
        return
    named = invoked(b, k)
    if named:
        c, local, via = named
        proof = reborrow(b, c)
    else:
        proof = returned(b, k)
        local, via = None, []
    if not proof or proof[1:] != (j, maker):
        return
    c = proof[0]
    if only(h for h in b.d.hir["application"] if h[8] == c.written[8]
            and b.d.source[h[6]:h[7]].decode().split("::")[-1] == c.target().split("::")[-1]) == c.written:
        return c, local, via


def explicit_field(b, j, maker, chain, head, goal, label, kind):
    """The field dot names an explicit loan, then its destination.
    Do not charge a second reborrow to this pair of statements.
    """
    q = b.events[j]
    stage = only(b.defs[q["place"]["local"]])
    if (stage is None or sole(b, stage) != j or not path_to(b, stage, j)
            or b.rows[j]["rule"] != "C8" or b.rows[maker]["rule"] != "C8"
            or b.site(stage) != b.site(j) or not b.events[stage].get("auto_ref")):
        return
    first = only(b.peers(b.events[stage]["at"], "Borrow"))
    if first is None or reference(b, first) != stage:
        return
    issue = b.events[first]
    p = issue["place"]
    l = p["local"]
    name = only(issue["fields"])
    if (not name or b.site(first) != b.site(j) or issue["kind"] != q["kind"]
            or issue["region"] == q["region"] or not b.v[l]["ref"]
            or len(p["projection"]) != 2 or p["projection"][0] != "deref"):
        return
    regions = b.raw["inferred" if issue["loan"] is None else "indexed"]
    active = set(region_points(regions.get(str(issue["region"]), "")))
    x, y = b.site(first)["span"]
    part = only(h for h in b.d.hir["field"] if h[4] == b.owner and x < h[0] < h[1] == y
                and str(h[-1]) == name)
    if (not part or not only(a for a in b.d.hir["address"] if a[4] == b.owner and a[:2] == (x, y))
            or b.d.source[x:part[0]].strip() != (b"&" if kind == "immutable" else b"&mut")
            or not resolved_use(b, l, list(part[6:8]), True)
            or any(tuple(b.events[k]["at"]) not in active for k in [j, *chain])):
        return
    for t in b.participants[l]:
        m = t.m
        key = m.binding
        if (m.role != "dot" or not key or key.local != l or m.endpoints != (m.handle, None)
                or m.line != m.end or not all(on_site(b, k, m) for k in [first, j, *chain])
                or not projection(b, first, key, name)
                or not only(h for h in b.d.hir["use"] if h[4:7] == (b.owner, key.start, key.stop)
                            and h[:2] == part[6:8] and h[-1] == key.name)):
            continue
        src = access_name(b, first, m)
        if not src or column(b, l, m, field=True) != src:
            continue
        borrow = t.match("[Tt]he " + quote(kind + " borrow of " + src + " starts here."),
                         quote(src + " borrowed (" + kind + ")."), context=qualifier(b, first))
        hit = t.match(head + quote(" receives " + label + " to " + src + "."),
                      "[Ss]tore " + quote(label + " to " + src + " in " + goal + "."), context=qualifier(b, j))
        cue = agreement(t, hit)
        if (cue is not None and (cue != "On this path, " or m.lane) and agreement(t, borrow) == cue
                and all(check_path(b, k, m, cue) for k in chain)):
            yield [first, stage, chain[0]], [j, maker], [borrow, hit]


def receipt(b, i, n, maker, parents, goal):
    chain = carried(b, i, n, maker, parents)
    j = only(b.peers(b.events[maker]["at"], "Borrow"))
    if (not chain or j is None or reference(b, j) != maker or not b.events[maker]["auto_ref"]
            or b.site(j) != b.site(maker) or b.site(j)["macros"] or b.site(j)["span"] != b.site(j)["callsite"]):
        return
    q = b.events[j]
    l = q["place"]["local"]
    v = b.v[l]
    shared = q["kind"] == "Shared"
    regions = b.raw["inferred" if q["loan"] is None else "indexed"]
    live = set(region_points(regions.get(str(q["region"]), "")))
    if (q["place"]["projection"] != ["deref"] or q["fields"] or not v["ref"] or v["guard_ref"]
            or not v["ty"].startswith("&") or v["immutable_ref"] != v["copy_type"]
            or not shared and v["immutable_ref"] or any(tuple(b.events[k]["at"]) not in live for k in chain)):
        return
    ty = v["ty"][1:] if v["immutable_ref"] else v["ty"].removeprefix("&mut ")
    if erased(b.events[maker]["type"]) != ("&" if shared else "&mut ") + ty:
        return
    call_path = None
    ids, via = [j, maker, n], []
    kind = "immutable" if shared else "mutable"
    label = ("an " if shared else "a ") + kind + " reference"
    head = "[" + goal[0].upper() + goal[0] + "]" + quote(goal[1:])
    if b.scratch(l):
        call_path = result(b, j, maker, l)
        if not call_path:
            yield from explicit_field(b, j, maker, chain, head, goal, label, kind)
            return
        c, local, via = call_path
        ids.insert(0, c.result)
    for t in b.lines[written_row(b, j)]:
        m = t.m
        if (m.role != "arrow" or m.end != m.line or m.symbols[1] != "caller"
                or m.endpoints[1] is not None or not all(on_site(b, k, m) for k in ids + chain)):
            continue
        if call_path:
            if local is None:
                if m.endpoints[0] is not None or m.symbols[0] != c.target():
                    continue
            elif exact(b, m, local, c.written[6:8]) != c.target():
                continue
            hit = only(h for fn in c.names() if (h := t.match(
                head + quote(" gets " + label + " by reborrowing " + fn + "’s result."),
                head + quote(" gets a reborrow of " + fn + "’s result."), context=qualifier(b, j))))
        else:
            name = exact(b, m, l, b.site(j)["span"])
            if not name:
                continue
            hit = t.match(head + quote(" receives " + label + " to *" + name + "."),
                          quote("*" + name + " borrowed for " + goal + " (" + kind + ")."),
                          context=qualifier(b, j))
        cue = agreement(t, hit)
        if (cue is not None and (cue != "On this path, " or m.lane)
                and all(check_path(b, k, m, cue) for k in ids + chain)):
            yield ids, via, [hit]
