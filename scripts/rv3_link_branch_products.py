"""Conditional assignments with different aggregate writers on each arm.

The origin dot belongs to the operand, the conditional receipt belongs
to the assigned column. Keep the common store separate from each arm
so a missing sibling cannot justify the merged result.
"""
from rv3_arguments import sole
from rv3_borrows import erased, mut_required
from rv3_contact import column, on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_consumed import match_arm
from rv3_link_destructure import alternatives
from rv3_link_issuance import reference, subject
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_members import activated, identify, position, source
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path
from rv3_receipts import inputs
from rv3_transfers import using
from rv3_writes import written


def branches(b, put):
    w = b.events[put]
    place = w["place"]
    k = place["local"]
    sent = using(b, put)
    if (sent is None or place["projection"] or w["fields"] or not b.root(k)
            or b.v[k]["guard_ref"] or w["unsize_slice"]):
        return
    read = b.events[sent]
    p = read["place"]
    l = p["local"]
    if (p["projection"] or read["fields"] or not b.scratch(l) or read["k"] != "Move"
            or not read["move_out"] or not read["copy_type"] == b.v[l]["copy_type"] == b.v[k]["copy_type"]
            or not b.v[k]["ty"] == erased(w["type"]) == erased(read["type"]) == b.v[l]["ty"]
            or only(q for q in b.users[l] if b.events[q]["k"] in READS | LEND) != sent):
        return
    starts = b.defs[l]
    edit = written(b, put)
    site = b.site(put)
    origin = b.v[l]["source"]
    if (len(starts) < 2 or not edit or edit[-1] != "assign" or site["macros"] or origin["macros"]
            or site["span"] != site["callsite"] or b.site(sent) != site
            or tuple(site["span"]) not in (edit[:2], edit[6:8]) or not resolved_use(b, k, list(edit[6:8]), True)
            or not list(edit[10:12]) == origin["span"] == origin["callsite"]
            or not alternatives(b, l, sent, starts)):
        return
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == edit[10:12]]
    if (len(legs) != len(starts) or len({h[5] for h in legs}) != 1
            or {h[6] for h in legs} != set(range(len(starts)))):
        return
    for i in starts:
        e = b.events[i]
        x, y = b.site(i)["span"]
        leg = only(h for h in legs if h[0] <= x < y <= h[1] and h[-1] in ("if", "else", "match"))
        if (not leg or e["place"] != p or e["type"] != read["type"] or b.site(i)["macros"]
                or e["k"] != "Assignment" or not e.get("aggregate") or e["op"] != "Aggregate"
                or e["fields"] or b.site(i)["span"] != b.site(i)["callsite"]):
            return
        legs.remove(leg)
    return edit, sent, starts


def condition(b, n, m, cue):
    if check_path(b, n, m, cue):
        return True
    return b.d.on_branch(m) and only(q for c, q in match_arm(b, n, local=True) if c == cue) is not None


def context(b, n):
    return lambda m, words, j, size: size == 1 and condition(b, n, m, words[j][0])


def destinations(b, put, edit, starts, path, noun):
    k = b.events[put]["place"]["local"]
    i = path[0][0]
    for t in b.participants[k]:
        m = t.m
        key = m.binding
        if (m.role != "dot" or not key or m.line != m.end or not on_site(b, put, m)
                or m.endpoints != (m.handle, None) or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["use"] if h[:2] == edit[6:8]
                            and h[4:7] == (b.owner, key.start, key.stop) and h[-1] == key.name)):
            continue
        goal = position(b, put, path, m)
        if not goal:
            continue
        hit = t.match(quote(goal + " receives " + noun + "."),
                      quote("store " + noun + " in " + goal + "."), context=context(b, i))
        cue = agreement(t, hit)
        if (cue and cue != "On this path, " and not any(condition(b, q, m, cue) for q in starts if q != i)
                and all(condition(b, q, m, cue) for q, _ in path)):
            yield goal, hit, cue


def live(b, issue, until):
    q = b.events[issue]
    data = b.raw["inferred" if q["loan"] is None else "indexed"]
    return tuple(b.events[until]["at"]) in region_points(data.get(str(q["region"]), ""))


def verified(b, site, n):
    q = b.events[site.read]
    l = q["place"]["local"]
    if not b.root(l) or b.v[l]["guard_ref"]:
        return False
    if site.what == "copy":
        return (not q["place"]["projection"] and not q["fields"] and not q["move_out"] and b.v[l]["copy_type"]
                and erased(q["type"]) == b.v[l]["ty"])
    if (site.what not in ("immutable", "mutable") or reference(b, site.read) != site.start
            or not live(b, site.read, n) or not path_to(b, site.read, n)):
        return False
    if site.activation is not None:
        a = b.events[site.activation]
        if (a["at"] != b.events[n]["at"] or a["place"] != q["place"] or q["k"] != "Reservation"
                or a["loan"] != q["loan"] or not b.events[site.start]["auto_ref"]):
            return False
    elif q["k"] != "Borrow":
        return False
    if site.indirect:
        j, stage = site.indirect
        if (reference(b, j) != stage or not live(b, j, n) or not b.events[stage]["auto_ref"]
                or b.events[j]["region"] == q["region"]
                or erased(b.events[stage]["type"]) != erased(b.events[site.start]["type"])
                or not all(b.rows[x]["rule"] or b.reasons[x] for x in site.indirect)):
            return False
    return True


def continues(t, hit, cue):
    """The first sentence can carry the condition for a following one."""
    if hit and agreement(t, hit) is not None:
        return all(next((p for p, _ in reversed(seq[:j + 1]) if p), "") == cue
                   for seq, (j, _) in zip(t.words, hit[1:], strict=True))


def copied(b, q, m):
    l = b.events[q]["place"]["local"]
    key = m.binding
    span = tuple(b.site(q)["span"])
    if (key and b.d.by_definition.get((b.body, key.start, key.stop)) == key
            and span in b.d.tokens[m.handle] and (key.start, key.stop) in b.d.tokens[m.handle]
            and only(h for h in b.d.hir["use"] if h[:2] == span and h[-1] == key.name
                     and h[4:7] == (b.owner, key.start, key.stop))):
        return column(b, l, m)


def offers(b, put, edit, starts, path, site):
    q = site.read
    l = b.events[q]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or not m.binding or m.endpoints != (m.handle, None)
                or m.line != m.end or not on_site(b, q, m)):
            continue
        src = copied(b, q, m) if site.what == "copy" else subject(b, q, m)
        if not src:
            continue
        noun = site.given + src
        names = [noun]
        if src in (m.column, "*" + m.column):
            from rv3_contact import declaration_name
            which = declaration_name(b, m.binding, m.handle, m.column, note=m)
            if which:
                names.append(site.given + ("*" if src.startswith("*") else "") + which)
        for goal, hit, cue in (row for name in names for row in destinations(b, put, edit, starts, path, name)):
            if not condition(b, q, m, cue):
                continue
            if site.what != "copy" and any(
                    j != q and b.events[j]["k"] in LEND and b.events[j]["place"] == b.events[q]["place"]
                    and (b.events[j]["kind"] == "Shared") == (site.what == "immutable")
                    and on_site(b, j, m) and condition(b, j, m, cue) for j in b.users[l]):
                continue
            if site.what == "copy":
                start = t.match(quote("This prepares " + noun + " for " + goal + " if the assignment is reached."),
                                quote(noun + " prepared for a possible assignment to " + goal + "."),
                                context=context(b, q))
            elif site.activation is None:
                kind = site.what
                req = kind == "mutable" and mut_required(b, m, b.events[q]["place"])
                text = "requires mut on " + m.column if req else ""
                tail = (" (" + text + ")") if req else ""
                short = (", " + text) if req else ""
                start = t.match("[Tt]he " + quote(kind + " borrow of " + src + " starts here" + tail + "."),
                                quote(src + " borrowed (" + kind + short + ")."), context=context(b, q))
            else:
                start = identify(b, t, src, goal, site)
            if not continues(t, start, cue):
                continue
            hits = [start, hit]
            if site.activation is not None:
                active = activated(b, site, src)
                if not active or active[0] != t.target or not continues(t, active, cue):
                    continue
                if active == start:
                    # One "during construction" clause can describe
                    # the two phases only at consecutive instructions.
                    k, j = b.events[q]["at"]
                    if b.events[site.activation]["at"] != [k, j + 1]:
                        continue
                else:
                    hits.append(active)
            yield hits


def record(b, ids, refs, reason, via):
    claims = [q for q in ids if not b.rows[q]["rule"] and not b.reasons[q]]
    if claims:
        support = dict.fromkeys([*via, *ids])
        b.record(claims, refs, reason, via=[q for q in support if q not in claims])
    return all(b.rows[q]["rule"] or b.reasons[q] for q in ids)


def field(b, put, edit, starts, path, n):
    i = path[-1][0]
    e = b.events[n]
    j = b.definition(n)
    if (j is None or e["k"] != "Move" or not e["move_out"] or e["fields"]
            or b.site(n) != b.site(i) or not path_to(b, j, n) or sole(b, j) != n
            or b.events[j]["place"] != e["place"] or b.events[j]["type"] != e["type"]
            or b.v[e["place"]["local"]]["copy_type"] != e["copy_type"]
            or member(b, i, n) != tuple(b.site(j)["span"])):
        return
    chain = [put, *(v for v, _ in path)]
    if b.events[j].get("aggregate"):
        if j in chain:
            return
        nested = product(b, put, edit, starts, j, path)
        if not nested:
            return
        ids, refs = nested
        if record(b, [n], refs, "nested value supplied on this arm", ids + chain):
            return [n, *ids], refs
        return
    site = source(b, put, n, j, edit=edit)
    if not site or not verified(b, site, n):
        return
    refs = only(offers(b, put, edit, starts, path, site))
    if not refs:
        return
    ids = [site.read, site.start, n]
    if site.activation is not None:
        ids.append(site.activation)
    if record(b, ids, refs, "conditional assignment of one member", chain + list(site.indirect)):
        return [*ids, *site.indirect], refs


def product(b, put, edit, starts, i, path):
    parts = inputs(b, i)
    if not parts:
        return
    completed = [field(b, put, edit, starts, path + ((i, pos),), n) for pos, n in parts.items()]
    if not all(completed):
        return
    ids = [q for steps, _ in completed for q in steps]
    refs = [r for _, hits in completed for r in hits]
    for pos in b.events[i]["aggregate"].get("constants", ()):
        hit = only(destinations(b, put, edit, starts, path + ((i, pos),), "a constant"))
        if not hit:
            return
        refs.append(hit[1])
    if (len(set(ids)) == len(ids) and all(refs.count(r) == 1 for r in refs)
            and record(b, [i], refs, "all members of one conditional value", [put, *ids])):
        return [i, *ids], refs


def branch_products(b):
    for put in b.kind["Assignment"]:
        if b.rows[put]["rule"] or b.reasons[put] or not (path := branches(b, put)):
            continue
        edit, sent, starts = path
        completed = [product(b, put, edit, starts, i, ()) for i in starts]
        if not all(completed):
            continue
        ids = [q for steps, _ in completed for q in steps]
        refs = [r for _, hits in completed for r in hits]
        if len(set(ids)) == len(ids) and all(refs.count(r) == 1 for r in refs):
            record(b, [sent, put], refs, "assigned product received from every arm", ids)
