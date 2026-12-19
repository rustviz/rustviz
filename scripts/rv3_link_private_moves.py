"""Moving a named value into its own private operand slot.

Both MIR entries describe one instruction at the written use. Check
the next read to identify the slot and leave that separate read and
the surrounding aggregate for their own proofs.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import resolved_use
from rv3_link_conditional_moves import moves
from rv3_link_copies import private
from rv3_link_patterns import path_to, positional
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_literals import literal, staged
from rv3_observe import only, quote
from rv3_transfers import noncopy


def slot(b, q, pos):
    route = staged(b, q, pos)
    if not route:
        return
    n, a, j = route
    first, w, final = (b.events[i] for i in route)
    k = w["place"]["local"]
    l = first["place"]["local"]
    use = b.site(n)
    span = use["span"]
    if (not noncopy(first) or not noncopy(final) or b.v[l]["ref"] or b.v[k]["ref"] or b.v[k]["copy_type"]
            or first["place"]["projection"] or w["place"]["projection"] or final["place"] != w["place"]
            or final["fields"] or sole(b, a) != j or not b.scratch(k)
            or not private(b, a, k, span) or not b.v[k]["ty"] == b.v[l]["ty"] == erased(w["type"])
            or not first["repr"] == w["repr"] == final["repr"]
            or not b.v[k]["needs_drop"] == b.v[l]["needs_drop"] == w["repr"]["glue"]
            or not resolved_use(b, l, span, True) or b.site(j) != b.site(q.event)
            or b.site(j)["span"] != b.site(j)["callsite"] or not path_to(b, a, j)):
        return
    return route


def solo(b, a):
    loss = only(moves(b, a))
    if not loss:
        return
    n, t, name, cue, hit = loss
    m = t.m
    if (not anchored(b, m) or m.symbols[0].partition("@")[0] != name or cue == "On this path, "
            or not dot(b, a, m) or not all(p == [0, 2] for p in hit[1:])):
        return
    if all(len(style) == 2 for style in t.words):
        return [hit]
    if not all(len(style) == 3 for style in t.words):
        return
    ty = b.v[m.binding.local]["ty"].partition("<")[0].split("::")[-1]
    more = t.match(quote(f"This {ty} value isn’t Copy."), quote(f"{name} has a non-Copy type."),
                   context=lambda mark, seq, j, size: j == 2 and not seq[j][0])
    if more:
        return [hit, more]


def private_moves(b):
    for i in b.kind["Assignment"]:
        if not b.events[i].get("aggregate"):
            continue
        q = literal(b, i) or positional(b, i)
        if not q:
            continue
        for pos in q.operands:
            path = slot(b, q, pos)
            if not path:
                continue
            n, a, j = path
            if b.reasons[n] or b.rows[n]["rule"]:
                continue
            hits = solo(b, a)
            if hits:
                b.record([n, a], hits, "whole move at its private operand slot", via=[j, i])
