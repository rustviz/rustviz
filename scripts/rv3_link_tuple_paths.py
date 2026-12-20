"""Check the complete field path into and out of a temporary tuple.

A tuple position, a tuple-struct field and a variant payload can all
have index zero. Recover every step and its type separately.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors, column, on_site, qualifier, resolved_use
from rv3_link_branch_products import continues, record
from rv3_link_patterns import binding, path_to, positional
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_literals import literal, location, pattern_row, staged
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_products import field_of
from rv3_transfers import arrow_phrase, noncopy, payload, tuple_fields, using


def fields(b, q, n):
    e = b.events[n]
    path = e["place"]["projection"]
    if (not noncopy(e) or e["place"]["local"] != q.local or not path or b.site(n)["macros"]
            or not e["fields"] or b.site(n)["callsite"] != b.site(n)["span"]):
        return
    first = e["fields"][0]
    if not first.isdecimal() or first != str(int(first)):
        return
    pos = int(first)
    if path[0] != dict(field=pos) or pos not in q.operands or pos >= q.shape["arity"]:
        return
    into = q.operands[pos]
    member = b.events[into]
    a = b.definition(into)
    # A field with several incoming definitions needs a separate
    # receipt for each alternative and is handled by the join rules.
    if (not noncopy(member) or b.site(into) != b.site(q.event) or a is None
            or sole(b, a) != into or b.site(a)["span"] != q.members[pos]
            or b.events[a]["type"] != member["type"] or b.events[a]["place"] != member["place"]):
        return
    ty = erased(member["type"])
    if b.v[member["place"]["local"]]["ty"] != ty:
        return
    if q.shape["arity"] == 2:
        pair = tuple_fields(b.v[q.local]["ty"])
        if not pair or pair[pos] != ty:
            return
    result = [first]
    if len(path) == 2 and len(e["fields"]) == 2 and not ty.startswith("("):
        # A tuple struct built as an operand. Its field numbers come
        # from the constructor and must match the actual stored member.
        inner = positional(b, a)
        if (not inner or inner.shape["kind"] != "struct" or inner.shape["destructor"]
                or inner.event != a):
            return
        idx = only(k for k in inner.operands if path[1] == dict(field=k) and e["fields"][1] == str(k))
        if idx is not None and e["type"] == b.events[inner.operands[idx]]["type"]:
            return [first, str(idx)]
        return
    variant = path[-2:] == [dict(downcast=1), dict(field=0)]
    steps = path[1:-2] if variant else path[1:]
    names = e["fields"][1:-1] if variant else e["fields"][1:]
    if len(steps) != len(names):
        return
    for step, label in zip(steps, names, strict=True):
        pair = tuple_fields(ty)
        if not pair or label not in ("0", "1") or step != dict(field=int(label)):
            return
        ty = pair[int(label)]
        result.append(label)
    if variant:
        part = payload(b, n)
        if (not part or e["fields"] != [*result, "0"] or ty != "std::option::Option<std::string::String>"
                or e["type"] != "std::string::String"):
            return
        case, offset, info, index, rest = part
        if (offset == len(result) and index == 0 and not rest and info["name"] == "Some" and info["arity"] == 1
                and e["place"] in info["parts"] and b.reaches(q.event, case[-1])):
            return [*result, "Some"]
        return
    if ty == erased(e["type"]):
        return result


def selected(b, q, n, path):
    # The first different tuple field separates the places. Neither
    # moving a parent nor moving a different variant qualifies.
    def other(j):
        sibling = fields(b, q, j)
        return sibling and any(x != y and x.isdecimal() and y.isdecimal() for x, y in zip(path, sibling))
    return b._reaches(q.event, n, sibling=other)


def describe(where, path):
    for label in path:
        where = "the String in " + where if label == "Some" else field_of(where, label)
    return where


def at_pattern(b, n, m):
    # A branch can start at the pattern, before its body. Check
    # the actual pattern leg and the stroke on this temporary.
    lanes = {s.lane for s, _ in b.d.strokes if s.role == "branch_line" and s.lane
             and s.handle == m.handle and s.line == m.line and pattern_row(b, n, s)}
    return pattern_row(b, n, m) and lanes == ({m.lane} if m.lane else set())


def visible(b, q, n, path, t, goal):
    src = describe(q.noun, path)
    lost = describe("this temporary", path)
    wording = ["[Tt]" + quote(lost[1:] + " moved out."), quote("You can’t use the whole temporary.")]
    for s in b.participants[q.local]:
        m = s.m
        if (not location(b, s, q.local) or not at_pattern(b, n, m) or m.endpoints != (m.handle, None)
                or tuple(b.site(q.event)["span"]) != (m.binding.start, m.binding.stop)):
            continue
        hit = s.match(wording, wording, context=qualifier(b, n))
        if not hit:
            continue
        for a in b.overlays[0, q.local]:
            r = a.m
            if (not location(b, a, q.local, 0) or r.endpoints != (m.handle, t.m.handle)
                    or not pattern_row(b, n, r) or column(b, t.m.binding.local, r, 1) != goal):
                continue
            edge = a.match(*arrow_phrase(b, n, src, goal), context=qualifier(b, n, distinguish="Some" in path))
            cue = agreement(a, edge)
            if cue is not None and cue != "On this path, " and continues(s, hit, cue):
                yield [edge, hit]
    if not any(key.body == b.body and key.local == q.local for key in b.d.temp_bindings.values()):
        marker = "[Mm]ove from " + quote(src + ".")
        hit = t.match(marker, marker, context=qualifier(b, n, distinguish="Some" in path))
        if hit and agreement(t, hit) not in ("On this path, ", None):
            yield [hit]


def extractions(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or not noncopy(b.events[n]):
            continue
        p = b.events[n]["place"]
        if not p["projection"] or not b.scratch(p["local"]) or b.site(i) != b.site(n):
            continue
        a = only(b.defs[p["local"]])
        q = literal(b, a) if a is not None else None
        if not q or q.shape["kind"] != "tuple":
            continue
        path = fields(b, q, n)
        if not path or not selected(b, q, n, path):
            continue
        for t, goal in binding(b, q, n, i):
            key = t.m.binding
            if (any(z != i and written_row(b, z) == t.m.line for z in b.defs[key.local])
                    or not only(r for r in b.d.hir["definition"] if r[4] == b.owner
                                and r[:2] == (key.start, key.stop) and r[-1] == key.name)
                    or key.name != goal or (key.start, key.stop) not in b.d.tokens[t.m.handle]
                    or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
                continue
            hits = only(visible(b, q, n, path, t, goal))
            if hits:
                record(b, [n, i], hits, "temporary tuple field delivered to a pattern binding",
                       [a, q.operands[int(path[0])]])


def offered(b, top, pos, inner, k):
    route = staged(b, inner, k)
    if not route:
        return
    read, store, transfer = route
    e = b.events[read]
    l = e["place"]["local"]
    span = tuple(inner.members[k])
    if (not noncopy(e) or e["place"]["projection"] or not b.root(l)
            or b.v[l]["copy_type"] or b.v[l]["ty"] != erased(e["type"]) or b.site(read) != b.site(store)
            or not resolved_use(b, l, list(span), True) or not path_to(b, store, inner.event)
            or not path_to(b, inner.event, top.event)):
        return
    dest = describe(top.noun, [str(pos), str(k)])
    for s, src in anchors(b, l):
        m = s.m
        key = m.binding
        if (src != key.name or not {span, (key.start, key.stop)} <= b.d.tokens[m.handle]
                or not only(u for u in b.d.hir["use"] if u[:2] == span and u[-1] == src
                            and u[4:7] == (b.owner, key.start, key.stop))
                or not all(dot(b, j, m) for j in [*route, inner.event, top.event])):
            continue
        loss = s.match([quote(f"{src} moves to {dest}."), quote(f"You can’t use {src}.")],
                       [quote(f"{src} moved to {dest}."), quote("Unusable.")], context=qualifier(b, read))
        cue = agreement(s, loss)
        if cue is None or cue == "On this path, ":
            continue
        for t in b.overlays[1, top.local]:
            arrow = t.m
            if (not location(b, t, top.local, 1) or arrow.endpoints[0] != m.handle
                    or column(b, l, arrow, 0) != src or not on_site(b, read, arrow)
                    or not on_site(b, transfer, arrow) or not on_site(b, top.event, arrow)):
                continue
            edge = t.match(*arrow_phrase(b, read, src, dest), context=qualifier(b, read))
            if agreement(t, edge) == cue:
                yield route, [edge, loss], arrow.endpoints[1]


def insertions(b):
    for a in b.kind["Assignment"]:
        if (b.events[a].get("aggregate") or {}).get("kind") != "tuple":
            continue
        inner = literal(b, a)
        if not inner or len(inner.operands) != inner.shape["arity"]:
            continue
        move = sole(b, a, {"Move"})
        if move is None or not noncopy(b.events[move]):
            continue
        m = b.events[move]
        j = only(b.peers(m["at"], "Assignment"))
        top = literal(b, j) if j is not None else None
        pos = m["ordinal"]
        if (not top or top.shape["kind"] != "tuple" or top.operands.get(pos) != move
                or top.members[pos] != b.site(a)["span"] or m["type"] != b.events[a]["type"]
                or m["place"] != b.events[a]["place"] or b.site(move) != b.site(j)):
            continue
        parts = [only(offered(b, top, pos, inner, k)) for k in inner.operands]
        if not all(parts) or len({h for _, _, h in parts}) != 1:
            continue
        claims = [n for route, _, _ in parts for n in route]
        refs = [hit for _, hits, _ in parts for hit in hits]
        if len(set(claims)) == len(claims) and len({r[0] for r in refs}) == len(refs):
            record(b, [*claims, a, move], refs, "all fields placed into the inner tuple at a specific position", [j])


def tuple_paths(b):
    extractions(b)
    insertions(b)
