"""A single-field variant with an inline tuple payload.

Check the containing variant and the individual, numbered fields of
its payload. A tuple disappears into the variant without a separate
source binding. Credit this handoff only with all its inputs, its
unique MoveOut and the variant receipt at the same destination.
"""
from rv3_arguments import sole
from rv3_borrows import erased, mut_required
from rv3_contact import column, on_site
from rv3_link_branch_ends import unique
from rv3_link_initializers import destination
from rv3_link_issuance import paired, reference, subject
from rv3_link_patterns import path_to
from rv3_members import conditioned, identify, loss, receipt, source
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_products import field_of
from rv3_receipts import inputs, receipt as shape
from rv3_transfers import noncopy, operand


def transfer(b, n, span):
    e = b.events[n]
    i = b.definition(n)
    if (i is None or e["k"] != "Move" or not e["move_out"] or e["place"]["projection"]
            or sole(b, i) != n or not path_to(b, i, n) or b.site(i)["macros"]
            or not b.site(i)["span"] == b.site(i)["callsite"] == list(span)):
        return
    v = b.v[e["place"]["local"]]
    w = b.events[i]
    if (w["place"] == e["place"] and w["type"] == e["type"] and erased(w["type"]) == v["ty"]
            and v["copy_type"] == e["copy_type"] and (e["copy_type"] or noncopy(e))):
        return i


def variant(b, i):
    e = b.events[i]
    shape = e.get("aggregate")
    l = e["place"]["local"]
    if (not shape or shape["kind"] != "enum" or shape["arity"] != 1 or len(shape["fields"]) != 1
            or shape["adt"] != e["type"].split("<")[0].split("::")[-1]
            or not b.root(l) or e["place"]["projection"] or erased(e["type"]) != b.v[l]["ty"]
            or b.site(i)["macros"] or b.site(i)["span"] != b.site(i)["callsite"]):
        return
    span = tuple(b.site(i)["span"])
    if shape["fields"] == ["0"]:
        app = only(b.applications.get(span, ()))
        if (not app or app[-2:] != (1, "call") or not app[0] == app[6] < app[7] < app[1]
                or b.d.source[app[6]:app[7]].decode().partition("::<")[0].split("::")[-1] != shape["name"]):
            return
        arg = only(h for h in b.d.hir["argument"] if h[4:6] == app[4:6])
        if not arg or arg[6] != 0 or not app[7] < arg[0] < arg[1] < app[1]:
            return
    else:
        app = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[:2] == span)
        if not app or app[6:] != ("struct", 1):
            return
        arg = only(h for h in b.d.hir["member_expr"] if h[4:6] == app[4:6])
        if not arg or arg[6] != shape["fields"][0] or not app[0] < arg[0] < arg[1] < app[1]:
            return
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and h[0] <= app[0] < app[1] <= h[1]
                and list(h[10:12]) == b.v[l]["source"]["span"])
    sent = (inputs(b, i) or {}).get(0)
    if not init or sent is None or b.reasons[sent] or b.rows[sent]["rule"]:
        return
    j = transfer(b, sent, arg[:2])
    if j is not None:
        return init, sent, j


def fields(b, j):
    e = b.events[j]
    shape = e.get("aggregate")
    if not shape or shape["kind"] != "tuple" or not shape["arity"]:
        return
    expr = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner
                and list(h[:2]) == b.site(j)["span"])
    slots = inputs(b, j)
    if not expr or expr[6:] != ("tuple", shape["arity"]) or not slots:
        return
    items = sorted((h for h in b.d.hir["member_expr"] if h[4:6] == expr[4:6]), key=lambda h: h[0])
    if [h[6] for h in items] != list(range(shape["arity"])):
        return
    left = expr[0]
    for item in items:
        if not left < item[0] < item[1] < expr[1]:
            return
        if item[6] not in slots and not only(h for h in b.d.hir["literal"]
                                             if h[4] == b.owner and h[:2] == item[:2]):
            return
        left = item[1]
    return [(slots.get(h[6]), h[:2]) for h in items]


def same_arm(b, i, t, hit):
    if not hit or not unique(t, hit):
        return False
    p, q = (words[k][0] for words, (k, _) in zip(t.words, hit[1:], strict=True))
    if p != q or not check_path(b, i, t.m, p):
        return False
    return not any(j != i and on_site(b, j, t.m) and check_path(b, j, t.m, p)
                   for j in b.defs[b.events[i]["place"]["local"]])


def beginning(b, site, s, src, goal):
    i = site.read
    if site.what in ("immutable", "mutable"):
        if reference(b, i) != site.start or subject(b, i, s.m) != src:
            return
        why = "requires mut on " + s.m.column.split(".")[0]
        needed = site.what == "mutable" and mut_required(b, s.m, b.events[i]["place"])
        full = site.what + " borrow of " + src + " starts here" + (" (" + why + ")" if needed else "")
        brief = src + " borrowed (" + site.what + (", " + why if needed else "")
        return paired(b, i, s, "[Tt]he " + quote(full + "."), quote(brief + ")."))
    # The capitalized article is present on a standalone Brief clause.
    key = s.m.binding
    if not key or not only(h for h in b.d.hir["use"] if h[4] == b.owner
                           and h[:2] == tuple(b.site(i)["span"]) and h[5:7] == (key.start, key.stop)):
        return
    give = site.given + src
    return (identify(b, s, src, goal, site)
            or s.match("This provides " + quote(give + " for " + goal + "."),
                       quote(give[0].upper() + give[1:] + " supplies " + goal + "."), context=conditioned(b, i)))


def component(b, i, j, t, n, span, goal):
    a = transfer(b, n, span)
    if a is None or b.events[a]["k"] != "Assignment":
        return
    site = source(b, j, n, a)
    if not site or site.activation is not None:
        return
    if site.indirect:
        k, stage = site.indirect
        if (reference(b, k) != stage or not all(b.rows[u]["rule"] == "C8" for u in (k, stage))
                or b.events[k]["place"] != dict(b.events[site.read]["store"], projection=["deref"])):
            return
    r = site.read
    l = b.events[r]["place"]["local"]
    if not b.root(l) or not on_site(b, r, t.m):
        return
    for s in b.participants[l]:
        m = s.m
        if (m.role != "dot" or m.end != m.line or m.lane != t.m.lane or m.endpoints != (m.handle, None)
                or not on_site(b, r, m) or not (src := operand(b, r, m, None))):
            continue
        give = beginning(b, site, s, src, goal)
        take = receipt(b, t, i, site, src, goal)
        if not take and b.d.decls[t.m.binding][3] == t.m.line:
            value = site.given + src
            take = t.match(quote(goal + " receives " + value + "."),
                           quote("store " + value + " in " + goal + "."), context=conditioned(b, r))
        if not give or not take or not unique(t, take) or not unique(s, give):
            continue
        hits = [give, take]
        if site.what == "move":
            gone = loss(b, site, src, goal)
            if not gone:
                continue
            hits.append(gone)
        return [r, site.start, n], hits, site.indirect


def tuple_payloads(b):
    for i in b.kind["Assignment"]:
        found = variant(b, i)
        if not found:
            continue
        init, sent, j = found
        parts = fields(b, j)
        if not parts:
            continue
        e = b.events[i]
        l = e["place"]["local"]
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or not destination(b, l, t, init) or not on_site(b, i, m)
                    or not on_site(b, j, m) or not (name := column(b, l, m))):
                continue
            main = shape(b, i, t, name, inputs(b, i))
            if not main or main[1] or not same_arm(b, i, t, main[0]):
                continue
            target = "the " + e["aggregate"]["name"] + " payload of " + name
            via = [i]
            hits = [main[0]]
            for pos, (n, span) in enumerate(parts):
                goal = field_of(target, str(pos))
                if n is None:
                    title = goal[0].upper() + goal[1:]
                    value = t.match(quote(title + " now holds the assigned value."),
                                    quote(title + " gets its value."), context=conditioned(b, j))
                    if not value or value in hits or not unique(t, value):
                        break
                    hits.append(value)
                    continue
                item = component(b, i, j, t, n, span, goal)
                if not item:
                    break
                ids, refs, more = item
                if set(via).intersection(ids) or any(hit in hits for hit in refs):
                    break
                via.extend([*ids, *more])
                hits.extend(refs)
                if not b.reasons[n] and not b.rows[n]["rule"]:
                    b.record(ids, [main[0], *refs], "field supplied to tuple inside variant", via=[i, j, *more])
            else:
                b.record([j, sent], hits, "complete inline tuple into variant", via=via)
                if not b.reasons[i] and not b.rows[i]["rule"]:
                    b.record([i], [main[0]], "tuple-bearing variant at this branch", via=[j, sent])
                break
