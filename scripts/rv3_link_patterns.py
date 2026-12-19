"""Follow a non-Copy operand into a temporary and out to a pattern.

A source dot need not be on the binding's row. It has to say which
binding gets that value, and the binding in turn has to identify the
source. Tie the two receipts to one field, including the variant test
for a downcast. Do not treat an extraction as proof of other fields.
"""
from rv3_borrows import erased
from rv3_contact import anchors, column, on_site, qualifier, resolved_use
from rv3_literals import Product, location, pattern_row, projected, staged, written
from rv3_observe import only, quote
from rv3_receipts import inputs
from rv3_transfers import arrow_phrase, consequence, noncopy, payload, using
from rv3_unpack import reaches_member


def constructor(b, i):
    """Resolve a positional struct or variant constructor, lowered as Aggregate."""
    e = b.events[i]
    s = e.get("aggregate")
    if (s and s["kind"] in ("struct", "enum") and not s["destructor"]
            and e["repr"]["glue"] and b.v[e["place"]["local"]]["needs_drop"]):
        q = positional(b, i)
        if q and q.operands:
            return q


def positional(b, i):
    """Resolve slots for construction, without assuming the value can be taken apart."""
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    s = e.get("aggregate")
    if (not s or s["kind"] not in ("struct", "enum") or not s["arity"]
            or s["fields"] != list(map(str, range(s["arity"]))) or not b.scratch(l)
            or p["projection"] or only(b.defs[l]) != i or b.site(i)["macros"]
            or erased(e["type"]) != b.v[l]["ty"]
            or s["adt"] != e["type"].split("<")[0].split("::")[-1]):
        return
    if s["kind"] == "struct" and (s["name"] != s["adt"] or s["variant"] != 0):
        return
    app = only(b.applications.get(tuple(b.site(i)["span"]), ()))
    operands = inputs(b, i)
    if (not app or app[-2:] != (s["arity"], "call") or operands is None
            or not app[0] == app[6] < app[7] < app[1]):
        return
    target = b.d.source[app[6]:app[7]].decode()
    if target.partition("::<")[0].split("::")[-1] != s["name"]:
        return
    args = [r for r in b.d.hir["argument"] if r[4:6] == app[4:6]]
    members = {r[6]: list(r[:2]) for r in args if app[7] < r[0] < r[1] < app[1]}
    if len(args) == s["arity"] and set(members) == set(range(s["arity"])):
        return Product(i, l, s, operands, members, "a temporary value")


def path_to(b, start, end, selected=None):
    """Check that the stated destination is reached on normal completion.

    Allow a switch only on the proven discriminant of the value just
    constructed. A competing pattern, guard, return or break can make a
    definite 'the assignment to x uses that value' incorrect.
    """
    k, a = b.events[start]["at"]
    dest, z = b.events[end]["at"]
    seen = set()
    while k != dest:
        block = b.blocks[k]
        if k in seen or not block["real"] or block["cleanup"]:
            return False
        seen.add(k)
        if selected and k == selected[2]:
            k = selected[3]
            selected = None
        else:
            nxt = only(t for t in block["targets"] if not b.blocks[t[0]]["cleanup"])
            if not nxt or nxt[1] or nxt[0] in block.get("invalid", ()):
                return False
            k = nxt[0]
        a = -1
    return selected is None and a < z and b.blocks[k]["real"] and not b.blocks[k]["cleanup"]


def field_read(b, q, pos, n):
    e = b.events[n]
    part = b.events[q.operands[pos]]
    if (not noncopy(e) or not noncopy(part) or e["type"] != part["type"]
            or e["place"]["local"] != q.local or b.site(n)["macros"]):
        return
    steps = e["place"]["projection"]
    case = None
    if q.shape["kind"] == "enum":
        data = payload(b, n)
        if not data:
            return
        case, offset, variant, idx, rest = data
        if (offset or idx != pos or rest or e["fields"] != [str(pos)] or variant["arity"] != 1
                or variant["arity"] != q.shape["arity"] or variant["name"] != q.shape["name"]
                or variant["index"] != q.shape["variant"] or e["place"] not in variant["parts"]
                or not b.reaches(q.event, case[-1]) or not b.reaches(q.event, n)):
            return
        if (q.shape["adt"] == "Option" and variant["name"] == "Some"
                and e["type"] == "std::string::String"
                and b.events[q.event]["type"] == "std::option::Option<std::string::String>"):
            desc = "the String in " + q.noun
        else:
            desc = "the " + variant["name"] + " part of " + q.noun
    else:
        if steps != [dict(field=pos)]:
            return
        if q.shape["kind"] == "tuple":
            if not reaches_member(b, q, n, pos):
                return
        elif q.shape["kind"] != "struct" or not b.reaches(q.event, n):
            return
        desc = projected(b, q, n, q.noun)
    if desc and path_to(b, q.event, n, case):
        return desc


def binding(b, q, n, write):
    e = b.events[write]
    p = e["place"]
    v = b.v[p["local"]]
    source = only(v.get("names", ()))
    pat = v.get("pattern")
    x, y = b.site(write)["span"]
    if (using(b, write) != n or e["type"] != b.events[n]["type"]
            or p["projection"] or not v["user"] or v["copy_type"] or not source
            or not pat or source["place"] != p or erased(e["type"]) != v["ty"]
            or v["source"]["span"] != [x, y] or source["source"]["span"] != [x, y]):
        return
    a, z = b.site(q.event)["span"]
    u, w = pat["span"]
    if not u <= x < y <= w:
        return
    # The initializer, a let test, or the pattern of a particular match arm.
    direct = only(r for r in b.d.hir["initializer"] if r[4] == b.owner
                  and r[:2] == (a, z) and r[10:12] == (u, w))
    test = only(r for r in b.d.hir["test"] if r[4] == b.owner
                and r[6:8] == (u, w) and r[10:12] == (a, z))
    arm = only(r for (owner, _), r in b.d.legs.items() if owner == b.owner and r[-1] == "match"
               and r[8:10] == (u, w) and r[4] < a < z < u < w < r[0])
    if sum(bool(x) for x in (direct, test, arm)) != 1:
        return
    for t, name in anchors(b, p["local"]):
        m = t.m
        if (m.line != m.end or m.endpoints != (m.handle, None) or not pattern_row(b, n, m)
                or not x <= m.binding.start < m.binding.stop <= y
                or direct and b.d.decls.get(m.binding) != direct[6:10]):
            continue
        yield t, name


def movement(b, q, n, t, name, desc):
    marker = "[Mm]ove from " + quote(desc + ".")
    for item in [t, *b.participants[q.local]]:
        if item != t and (not location(b, item, q.local) or not pattern_row(b, n, item.m)):
            continue
        if hit := item.match(marker, marker, context=qualifier(b, n)):
            return [hit]
    # Where the field has its own arrow, pair it with the loss on
    # this exact temporary. A nearby arrow for a sibling is insufficient.
    field = projected(b, q, n, "this temporary")
    if not field or not field.startswith("the "):
        return
    form = ["[Tt]" + quote(field[1:] + " moved out."), quote("You can’t use the whole temporary.")]
    for src in b.participants[q.local]:
        if not location(b, src, q.local) or not pattern_row(b, n, src.m):
            continue
        loss = src.match(form, form, context=qualifier(b, n))
        if not loss:
            continue
        for a in b.overlays[0, q.local]:
            if (not location(b, a, q.local, 0) or not pattern_row(b, n, a.m)
                    or column(b, t.m.binding.local, a.m, 1) != name):
                continue
            if hit := a.match(*arrow_phrase(b, n, desc, name), context=qualifier(b, n)):
                return [hit, loss]


def origin(b, q, pos, route, t, name, n):
    i, stage, into = route
    e = b.events[i]
    l = e["place"]["local"]
    if (not noncopy(e) or e["place"]["projection"] or not b.root(l)
            or b.v[l]["copy_type"] or erased(e["type"]) != b.v[l]["ty"]
            or not resolved_use(b, l, q.members[pos], True) or not path_to(b, stage, q.event)):
        return
    for start, src in anchors(b, l):
        m = start.m
        if (not on_site(b, i, m) or not on_site(b, into, m)
                or m.line != m.end or m.endpoints != (m.handle, None)):
            continue
        # In a let chain the RHS can run after the first test but
        # before the branch body. A zero-height branch stroke on
        # this operand still requires a leg on its source dot.
        if not m.lane and any(s.hit and s.handle == m.handle and s.role == "branch_line" and s.lane
                              and s.line == m.line == s.end for s, _ in b.d.strokes):
            continue
        lost = consequence(b, i, src, name, m.line)
        if not lost or lost[0] != start.target:
            continue
        transfer = start.match(["[Tt]his moves " + quote(src + " into a temporary."),
                                quote("The assignment to " + name + " uses that value.")],
                               quote(src + " moves into a temporary for " + name + "."),
                               context=qualifier(b, i))
        receipt = t.match(quote(name + " receives the value moved from " + src + "."),
                          "[Ss]tore the value moved from " + quote(src + " in " + name + "."),
                          context=qualifier(b, n))
        if transfer and receipt:
            yield [lost, transfer, receipt]


def patterns(b):
    for i in b.kind["Assignment"]:
        if not b.events[i].get("aggregate"):
            continue
        q = written(b, i) or constructor(b, i)
        if not q or q.shape["kind"] == "array":
            continue
        for pos in q.operands:
            route = staged(b, q, pos)
            if not route or not any(not b.rows[j]["rule"] and not b.reasons[j] for j in route):
                continue
            for n in b.users[q.local]:
                if not (desc := field_read(b, q, pos, n)):
                    continue
                write = only(b.peers(b.events[n]["at"], "Assignment"))
                if write is None:
                    continue
                for t, name in binding(b, q, n, write):
                    proofs = only(origin(b, q, pos, route, t, name, n))
                    if proofs and (edge := movement(b, q, n, t, name, desc)):
                        b.record([*route, n, write], proofs + edge,
                                 "temporary field moved from source through pattern", via=[q.event])
