"""A fresh aggregate written through a private local into a named place.

Even if evaluation involves a drop of the old value, a receipt of the
new one cannot establish that destruction. Only follow the normal edge
and read the transfers described by the field and payload receipts.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import column, field_at, on_site, resolved_use
from rv3_link_patterns import path_to, positional
from rv3_literals import literal
from rv3_members import conditioned, identify, loss, source
from rv3_observe import READS, only, quote
from rv3_receipts import article
from rv3_results import result_names
from rv3_transfers import noncopy, operand, using
from rv3_writes import written


def replacement(b, a):
    e = b.events[a]
    p = e["place"]
    l = p["local"]
    if e.get("op") != "Use" or not b.root(l) or b.site(a)["macros"]:
        return
    n = using(b, a)
    if n is None or not noncopy(b.events[n]):
        return
    i = b.definition(n)
    if (i is None or not b.events[i].get("aggregate") or sole(b, i, READS) != n
            or b.events[n]["place"] != b.events[i]["place"] or not path_to(b, i, a)
            or b.events[n]["type"] != b.events[i]["type"] or erased(e["type"]) != erased(b.events[i]["type"])):
        return
    edit = written(b, a)
    if (not edit or edit[-1] != "assign" or b.site(a)["callsite"] != b.site(a)["span"]
            or not list(edit[10:12]) == b.site(i)["span"] == b.site(i)["callsite"]
            or not resolved_use(b, l, list(edit[6:8]), not p["projection"])
            or any(k != a and b.events[k]["place"] == p and written(b, k) == edit for k in b.defs[l])):
        return
    q = literal(b, i) or positional(b, i)
    if q and q.shape["kind"] in ("struct", "enum"):
        return q, n


def component(b, q, pos, a, t):
    """The field of the *new* value, at the destination column."""
    m = t.m
    p = b.events[a]["place"]
    l = p["local"]
    if (m.role != "dot" or m.end != m.line or m.endpoints != (m.handle, None)
            or not on_site(b, a, m) or not on_site(b, q.event, m)):
        return
    shown = column(b, l, m, field=True)
    if not shown or shown.startswith("*"):
        return
    base = shown.partition(".")[0]
    target = base
    ty = b.v[l]["ty"]
    name = erased(b.events[a]["type"])
    if not p["projection"]:
        if name != ty:
            return
    elif p["projection"] == ["deref"] and ty in ("&mut " + name, "std::boxed::Box<" + name + ">"):
        target = "(*" + base + ")"
    else:
        return
    s = q.shape
    if s["kind"] == "enum":
        if shown != base or pos or s["arity"] != 1:
            return
        if s["name"] == "Some" and name == "std::option::Option<std::string::String>":
            return "the String in " + target, None
        return "the " + s["name"] + " payload of " + target, None
    field = s["fields"][pos]
    label = base + "." + field
    if shown != label and (shown != base or label in b.d.columns.values()):
        return
    members = b.d.members[m.binding]
    if (pos,) in members and field_at(members, (pos,)) != field:
        return
    return target + "." + field, label


def case(text):
    return "[" + text[0].upper() + text[0].lower() + "]" + quote(text[1:])


def unique(t, hit):
    # A lender dot can repeat an identical start for two fields.
    # Only its separate field arrows disambiguate those two loans.
    left, right = (seq[k] for seq, (k, _) in zip(t.words, hit[1:], strict=True))
    return (left[0] == right[0] and (left[0] != "On this path, " or t.m.lane)
            and all(seq.count(s) == 1 for seq, s in zip(t.words, (left, right), strict=True)))


def received(b, t, n, addr, what):
    label, whole = addr
    begin = case(label) if label.startswith("the ") else quote(label)
    match = t.match(begin + quote(" receives " + what + "."),
                    "[Ss]tore " + quote(what + " in " + label + "."), context=conditioned(b, n))
    if not match:
        return
    hits = [match]
    if whole and what != "a constant":
        transfer = t.match("[Mm]oving the whole value carries " + quote(what + " into " + whole + "."),
                           case(what + " goes to " + whole + " with the whole value."), context=conditioned(b, n))
        if not transfer:
            return
        hits.append(transfer)
    if all(unique(t, h) for h in hits):
        return hits


def delivered(b, q, pos, t, addr):
    if pos not in q.operands:
        hit = received(b, t, q.event, addr, "a constant")
        if hit and pos in q.shape["constants"]:
            return [], hit, []
        return
    j = q.operands[pos]
    i = b.definition(j)
    read = b.events[j]
    if (i is None or sole(b, i, READS) != j or b.events[i]["place"] != read["place"]
            or not path_to(b, i, j) or not on_site(b, i, t.m)
            or erased(read["type"]) != b.v[read["place"]["local"]]["ty"]
            or b.events[i]["type"] != read["type"] or b.site(i)["macros"]
            or not b.site(i)["span"] == b.site(i)["callsite"] == q.members[pos]):
        return
    if b.events[i]["k"] == "CallResult":
        c = call(b, i)
        if not c or c.result != i or not c.written or not noncopy(read):
            return
        for fn in result_names(b, c):
            hits = received(b, t, i, addr, "the result of " + fn)
            if hits:
                return [i, j], hits, []
        return
    part = source(b, q.event, j, i)
    if (not part or part.activation is not None
            or erased(b.events[part.start]["type"]) != erased(read["type"])):
        return
    start = part.read
    l = b.events[start]["place"]["local"]
    if not b.root(l) or not on_site(b, start, t.m):
        return
    for s in (*b.overlays[0, l], *b.participants[l]):
        m = s.m
        if m.role == "arrow" and m.endpoints[1] == t.m.handle:
            endpoint = 0
        elif m.role == "dot" and m.endpoints == (m.handle, None):
            endpoint = None
        else:
            continue
        if m.end != m.line or not on_site(b, start, m):
            continue
        src = operand(b, start, m, endpoint)
        if not src:
            continue
        origin = identify(b, s, src, addr[0], part)
        if (not origin and part.what == "move" and m.role == "dot"
                and not b.events[start]["place"]["projection"]
                and any(r[4:7] == (b.owner, m.binding.start, m.binding.stop)
                        and list(r[:2]) == q.members[pos] for r in b.d.hir["use"])):
            origin = s.match("[Tt]his provides " + quote(part.given + src + " for " + addr[0] + "."),
                             case(part.given + src + " supplies " + addr[0] + "."), context=conditioned(b, start))
        hits = received(b, t, start, addr, part.given + src)
        if not origin or not unique(s, origin) or not hits:
            continue
        if part.what == "move":
            gone = loss(b, part, src, addr[0])
            if not gone or not unique(b.by_target[gone[0]], gone):
                continue
            hits.append(gone)
        return [start, part.start, j], [origin, *hits], list(part.indirect)


def whole(b, q, a):
    p = b.events[a]["place"]
    if p["projection"] or q.shape["kind"] != "struct" or set(q.shape["constants"]) != set(q.members):
        return
    for t in b.participants[p["local"]]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
                or not on_site(b, a, m) or not on_site(b, q.event, m)):
            continue
        name = column(b, p["local"], m)
        if name:
            what = article(q.shape["adt"])
            hit = t.match(quote(name + " now holds " + what + "."), quote(name + " holds " + what + "."),
                          context=conditioned(b, a))
            if hit and unique(t, hit):
                return hit


def whole_replacements(b):
    for a in b.kind["Assignment"]:
        chain = replacement(b, a)
        if not chain:
            continue
        q, n = chain
        dest = b.events[a]["place"]["local"]
        fields = []
        for pos in range(q.shape["arity"]):
            for t in b.participants[dest]:
                addr = component(b, q, pos, a, t)
                if addr and (proof := delivered(b, q, pos, t, addr)):
                    fields.append(proof)
                    break
        if not fields or len(fields) != q.shape["arity"]:
            continue
        ids = [i for group, _, _ in fields for i in group]
        hits = [ref for _, refs, _ in fields for ref in refs]
        via = [j for _, _, indirect in fields for j in indirect]
        if (len(set(ids)) != len(ids) or not set(q.operands.values()) <= set(ids)
                or any(hits.count(h) != 1 for h in hits)):
            continue
        reason = ("payload of a replacement variant" if q.shape["kind"] == "enum"
                  else "each field delivered by a whole replacement")
        if not q.operands:
            summary = whole(b, q, a)
            if not summary:
                continue
            hits.append(summary)
            reason = "whole replacement with all constant fields"
        b.record([*ids, q.event, n, a], hits, reason, via=via)
