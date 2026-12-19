"""Inputs and products on a function glyph with a resolved output field.

The glyph is attached to the function token. Its arrow may terminate
on a column reached only after packing the result into one or more
literals. Recover that entire path before reading any input on it.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_calls import call, logo
from rv3_contact import column, on_site, qualifier
from rv3_link_arguments import argument, components, receipt, writer
from rv3_link_call_pairs import supply
from rv3_link_constructed import claims
from rv3_link_nested import endpoint, ordinary
from rv3_link_offers import member
from rv3_members import position
from rv3_observe import only, quote
from rv3_products import container, element
from rv3_receipts import inputs
from rv3_transfers import noncopy


def packed(b, c, m):
    if (not logo(c, m) or m.end != m.line or m.binding or m.column or m.endpoints[0]
            or m.symbols[0] != c.target() or not on_site(b, c.result, m)):
        return
    key = b.binding(m, m.endpoints[1])
    if (not key or key.body != b.body or not b.root(key.local)
            or column(b, key.local, m, 1, field=True) != m.symbols[1].partition("@")[0]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    i = c.result
    path = []
    via = [i]
    while b.events[i]["place"]["local"] != key.local:
        j = sole(b, i)
        if (j is None or not noncopy(b.events[j]) or b.events[j]["op"] != "Aggregate"
                or not b.scratch(b.events[i]["place"]["local"])):
            return
        h = only(b.peers(b.events[j]["at"], "Assignment"))
        if (h is None or h in via or b.site(j) != b.site(h) or b.events[j]["fields"]
                or not (span := member(b, h, j)) or writer(b, j, list(span)) != i):
            return
        path.insert(0, (h, b.events[j]["ordinal"]))
        via.extend([j, h])
        i = h
    if not path or not position(b, i, path, m, 1):
        return
    pat = b.v[key.local].get("pattern")
    if (pat and not pat["macros"] and only(h for h in b.d.hir["initializer"] if h[4] == b.owner
            and h[6:10] == b.d.decls.get(key) and list(h[:2]) == b.site(i)["span"]
            and list(h[10:12]) == pat["span"] and h[10] <= key.start < key.stop <= h[11])):
        return via


def anchor(b, c, m):
    if full := endpoint(b, c, m):
        return full
    via = packed(b, c, m)
    if not via:
        return
    # All calls using this glyph's linked tokens on this row must
    # be accounted for. Keep only a unique path to this endpoint.
    apps = [h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == m.line
            and h[6:8] in b.d.tokens[m.handle]]
    if c.written not in apps or len(set(apps)) != len(apps):
        return
    ends = {m.endpoints[1]}
    for app in apps:
        if app == c.written:
            continue
        k = only(k for k in b.kind["CallResult"] if list(app[:2]) == b.site(k)["span"])
        other = k is not None and call(b, k)
        if not ordinary(b, other) or other.written != app or packed(b, other, m):
            return
        # Do not pick the remaining occurrence by elimination. Recover
        # the sibling's own positive proof on a different field column.
        sib = only(t.m for t in b.lines[m.line] if t.m.handle == m.handle and packed(b, other, t.m))
        if not sib or sib.endpoints[1] in ends:
            return
        ends.add(sib.endpoints[1])
    return via


def credit(b, ids, refs, reason, support):
    new = [j for j in ids if not b.reasons[j] and not b.rows[j]["rule"]]
    if new:
        via = dict.fromkeys([*support, *ids])
        b.record(new, refs, reason, via=[j for j in via if j not in new], unbound="fn")
    return all(b.reasons[j] or b.rows[j]["rule"] for j in ids)


def placed(b, t, via, ids, source, preposition, goal):
    i, j = ids
    hit = receipt(b, t, i, "[Tt]" + quote(f"he result of {source} moves {preposition} {goal}."),
                  "[Mm]" + quote(f"ove from {source}’s result {preposition} {goal}."))
    if (hit and all(on_site(b, n, t.m) and qualifier(b, n)(t.m, seq, k, w)
                    for n in [i, j, *via] for seq, (k, w) in zip(t.words, hit[1:], strict=True))
            and credit(b, ids, [hit], "call output placed in the stated input slot", via)):
        return hit


def array_receipts(b, t, i, name, group):
    """No indexed call receipt can stand next to a damaged sibling.

    A nullary variant (e.g. None) has no call input to account for.
    It gets no credit from a sibling's receipt.
    """
    shape = b.events[i]["aggregate"]
    receipts = []
    for pos, n in group.items():
        span = member(b, i, n)
        label = element(shape, pos, name)
        first = span and writer(b, n, list(span))
        if first is None or not label:
            return False
        variant = b.events[first].get("aggregate")
        if (variant and variant["kind"] == "enum" and not variant["arity"]
                and not variant["fields"] and not variant["constants"] and inputs(b, first) == {}):
            continue
        proof = components(b, t, first, n, label)
        if not proof or any(hit in receipts for hit in proof[1]):
            return False
        receipts.extend(proof[1])
    return bool(receipts)


def children(b, t, via, i, j, name):
    """Preserve the complete set of indexed receipts on an array glyph."""
    if i in via or not on_site(b, i, t.m) or not on_site(b, j, t.m):
        return
    group = inputs(b, i)
    if not group:
        return
    shape = b.events[i]["aggregate"]
    # The same call can produce several array elements on one mark.
    # Check all their distinct positions *before* recording any child.
    # Otherwise a duplicate index leaves an apparently valid sibling.
    if shape["kind"] == "array" and not array_receipts(b, t, i, name, group):
        return
    support = [*via, i, j]
    refs = []
    ids = []
    filled = True
    for idx, n in group.items():
        label = element(shape, idx, name)
        span = member(b, i, n)
        first = span and writer(b, n, list(span))
        if (first is None or not label or first in support or b.events[n]["fields"]
                or not b.scratch(b.events[n]["place"]["local"])
                or b.site(n) != b.site(i)):
            filled = False
            continue
        if b.events[first]["k"] == "CallResult":
            maker = call(b, first)
            hit = (ordinary(b, maker) and maker.result == first
                   and placed(b, t, support, [first, n], maker.target(), "into", label))
            result = hit and ([first, n], [hit])
        elif b.events[first].get("aggregate"):
            result = children(b, t, support, first, n, label)
        else:
            result = None
        if not result or set(ids).intersection(result[0]) or any(h in refs for h in result[1]):
            filled = False
            continue
        ids.extend(result[0])
        refs.extend(result[1])
    if (filled and not shape["constants"]
            and credit(b, [i, j], refs, "all inputs identified on the receiving glyph", [*via, *ids])):
        return [i, j, *ids], refs


def field_glyphs(b):
    if not any(t.m.role == "fn" and ("result" in t.m.words[0] or " receives " in t.m.words[0])
               for t in b.target):
        return
    for k in b.kind["CallResult"]:
        c = call(b, k)
        if not ordinary(b, c) or c.result != k:
            continue
        item = only((t, via) for t in b.lines[c.written[8]] if t.m.role == "fn"
                    and (via := anchor(b, c, t.m)))
        if not item:
            continue
        t, via = item
        groups = defaultdict(list)
        for pos, j in c.args.items():
            i = b.definition(j)
            if i is None:
                continue
            if b.events[i]["k"] == "CallResult":
                pair = supply(b, c, j)
                if pair and not b.events[j]["copy_type"]:
                    placed(b, t, via, [i, j], pair[1], "to", pair[2])
                continue
            shape = b.events[i].get("aggregate")
            if not shape:
                continue
            if shape["kind"] in ("enum", "struct"):
                groups[shape["name"]].append((i, j))
            if not argument(b, i, j) or not b.scratch(b.events[j]["place"]["local"]):
                continue
            fn = c.target()
            label = only(x for x in container(b, c, pos, i) if x.endswith(" in " + fn)
                         or x.endswith(" of " + fn) or x in (fn, fn + "’s receiver", fn + "’s argument"))
            if label:
                children(b, t, via, i, j, label)
        for group in groups.values():
            if (all(argument(b, i, j) and b.scratch(b.events[j]["place"]["local"]) for i, j in group)
                    and (proof := claims(b, c, t, group))):
                credit(b, *proof, "constructed input on a glyph with resolved output", via)
