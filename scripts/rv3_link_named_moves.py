"""A named move caption followed by a matching constructor field.

Require loss of use on the source, an exact arrow or a source clause
naming the field, and the receipt on its actual destination. For an
arm of a multi-line let, the receipt must include its completion row.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors, column, on_site
from rv3_link_branch_products import condition, record
from rv3_link_conditional_moves import writers
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, clause, initializer
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_members import position
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import noncopy, using


def whole(b, n, i):
    e = b.events[n]
    w = b.events[i]
    if (not noncopy(e) or b.site(n) != b.site(i) or e["op"] != "Aggregate"
            or w["fields"] or w["unsize_slice"] or w["successor"] is not None):
        return
    span = member(b, i, n)
    if not span or (a := only(writers(b, n, span) or ())) is None:
        return
    j = using(b, a)
    if j is None or not path_to(b, a, n) or b.site(a) != b.site(j):
        return
    r = b.events[j]
    p = r["place"]
    l = p["local"]
    v = b.v[l]
    if (not noncopy(r) or p["projection"] or r["fields"] or not b.root(l)
            or not v["user"] and not v["arg"] or v["copy_type"] or v["guard_ref"]
            or v["ref"] and (v["immutable_ref"] or not v["ty"].startswith("&mut "))
            or erased(r["type"]) != erased(e["type"]) or not r["repr"] == e["repr"] == b.events[a]["repr"]
            or v["needs_drop"] != r["repr"]["glue"] or v["ty"] != erased(r["type"])
            or only(k for k in b.users[l] if b.events[k]["k"] == "Move"
                    and written_row(b, k) == written_row(b, j)) != j):
        return
    return j, a


def agreement_at(b, q, t, ex, br):
    hit = t.match(ex, br, context=lambda m, seq, j, size: not any(p for p, _ in seq[j+1:j+size]))
    cue = agreement(t, hit)
    if cue not in (None, "On this path, ") and all(condition(b, n, t.m, cue) for n in q):
        return hit, cue


def moved_out(b, read, t, src, goal):
    m = t.m
    v = b.v[m.binding.local]
    movable = origin(b, read, m, m.binding)
    if movable is None:
        return
    ty = v["ty"].partition("<")[0].split("::")[-1]
    left = [quote(f"{src} moves to {goal}."), quote(f"You can’t use {src}."),
            quote(f"This {ty} value isn’t Copy.")]
    right = [quote(f"{src} moved to {goal}."), quote("Unusable."), quote(f"{src} isn’t Copy.")]
    if movable:
        left[1] = quote(f"You can’t use {src} until you assign it a new value.")
        right[1] = quote("Unusable until reassigned.")
    return agreement_at(b, [read], t, left, right)


def deliveries(b, i, n, j):
    l = b.events[i]["place"]["local"]
    f = b.events[j]["place"]["local"]
    path = ((i, b.events[n]["ordinal"]),)
    for t in b.participants[l]:
        m = t.m
        if not all(dot(b, k, m) for k in (i, j)) or not anchored(b, m):
            continue
        h = initializer(b, i, m.binding)
        goal = position(b, i, path, m)
        if (not h or h[9] != m.line or not goal or goal != m.column
                or h[:2] != tuple(b.site(i)["span"])):
            continue
        for s, src in anchors(b, f):
            if not dot(b, j, s.m) or not dot(b, n, s.m):
                continue
            lost = moved_out(b, j, s, src, goal)
            receipt = agreement_at(b, [i, j], t, quote(goal + " receives the value moved from " + src + "."),
                                   "[Ss]tore " + quote("the value moved from " + src + " in " + goal + "."))
            if not lost or not receipt or receipt[1] != lost[1]:
                continue
            for edge in b.overlays[0, f]:
                r = edge.m
                if (r.role != "arrow" or r.endpoints != (s.m.handle, m.handle)
                        or column(b, f, r, 0) != src or position(b, i, path, r, 1) != goal
                        or r.end != r.line or not all(on_site(b, k, r) for k in (i, j))):
                    continue
                text = "[Mm]ove " + quote("from " + src + " to " + goal + ".")
                arrow = agreement_at(b, [i, j], edge, text, text)
                if arrow and arrow[1] == receipt[1]:
                    yield [lost[0], arrow[0], receipt[0]]


def some(b, i):
    e = b.events[i]
    shape = e.get("aggregate")
    if (shape and shape["kind"] == "enum" and shape["adt"] == "Option" and shape["name"] == "Some"
            and shape["variant"] == 1 and shape["arity"] == 1 and shape["fields"] == ["0"]
            and e["type"].startswith("std::option::Option<") and b.root(e["place"]["local"])):
        return e["place"]["local"]


def receiver(b, i, n):
    shape = b.events[i]["aggregate"]
    if (l := some(b, i)) is not None:
        if erased(b.events[i]["type"]) == "std::option::Option<" + erased(b.events[n]["type"]) + ">":
            return i, l, None, []
        return
    # One further constructor, constructing Some with a complete
    # single-field struct. Recover its field on the containing column.
    if (shape["kind"] != "struct" or shape["name"] != shape["adt"] or shape["variant"]
            or shape["arity"] != 1 or shape["fields"][0].isdecimal()):
        return
    moved = sole(b, i, {"Move"})
    if moved is None or not noncopy(b.events[moved]) or not path_to(b, i, moved):
        return
    out = only(b.peers(b.events[moved]["at"], "Assignment"))
    if (out is None or (l := some(b, out)) is None or b.site(out) != b.site(moved)
            or member(b, out, moved) != tuple(b.site(i)["span"]) or b.definition(moved) != i
            or b.events[moved]["place"] != b.events[i]["place"] or b.events[moved]["fields"]
            or not b.events[moved]["type"] == b.events[i]["type"]
            or erased(b.events[out]["type"]) != "std::option::Option<" + erased(b.events[i]["type"]) + ">"):
        return
    return out, l, shape["fields"][0], [moved]


def offers(b, i, n, read):
    picked = receiver(b, i, n)
    if not picked:
        return
    top, dest, field, via = picked
    src = b.events[read]["place"]["local"]
    v = b.v[src]
    for t, name in anchors(b, dest):
        m = t.m
        if not all(dot(b, k, m) for k in (read, i, top)) or not anchored(b, m):
            continue
        h = initializer(b, top, m.binding)
        if not h or not t.words[0]:
            continue
        goal = "the Some payload of " + name
        if field:
            goal = "field " + field + " of " + goal
        cue = t.words[0][0][0]
        if (cue == "On this path, " or not all(condition(b, k, m, cue) for k in (top, read))
                or not cue and tuple(b.site(top)["span"]) != h[:2]):
            continue
        for s, label in anchors(b, src):
            if (not dot(b, read, s.m) or not dot(b, top, s.m) or not condition(b, read, s.m, cue)
                    or origin(b, read, s.m, s.m.binding) is not False):
                continue
            term = "resource" if v["needs_drop"] else "value"
            loss = clause(s, cue, [quote(f"{label}’s {term} has moved."), quote(f"You can’t use {label}.")],
                          [quote(f"{label} moved."), quote("Unusable.")])
            offer = clause(s, cue, "[Tt]" + quote(f"his provides the value moved from {label} for {goal}."),
                           "[Tt]" + quote(f"he value moved from {label} supplies {goal}."))
            if not loss or not offer:
                continue
            if m.line == h[9]:
                if not field or h[:2] != tuple(b.site(top)["span"]):
                    continue
                full = [quote(name + " now holds the Some variant with 1 field."),
                        quote(goal[0].upper() + goal[1:] + f" receives the value moved from {label}.")]
                brief = [quote(name + " holds the Some variant (1 field)."),
                         quote(f"Store the value moved from {label} in {goal}.")]
            else:
                last = only(k for k, row in b.d.physical.items() if row == h[9])
                if last is None or h[9] < m.line or not cue or field:
                    continue
                when = f" once the let ends on L{last}."
                full = [quote(name + " holds the Some variant with 1 field" + when),
                        quote(f"The value for {goal} comes from moving {label}.")]
                brief = [quote(name + " holds the Some variant (1 field)" + when),
                         quote(f"Move {label} for {goal}.")]
            received = clause(t, cue, full, brief)
            if received:
                yield [loss, offer, received], [top, *via]


def named_moves(b):
    for n in b.kind["Move"]:
        if b.rows[n]["rule"] or b.reasons[n] or b.events[n]["op"] != "Aggregate":
            continue
        i = only(b.peers(b.events[n]["at"], "Assignment"))
        if i is None or not (step := whole(b, n, i)):
            continue
        j, a = step
        if b.root(b.events[i]["place"]["local"]):
            got = only(deliveries(b, i, n, j))
            if got:
                record(b, [j, a, n], got, "whole move to a named initializer field", [i])
                continue
        pair = only(offers(b, i, n, j))
        if pair:
            hits, via = pair
            record(b, [j, a, n], hits, "whole move to a field of a named Some", [i, *via])
