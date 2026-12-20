"""An if-let transfers a mutable reference out of a named Option.

The two sentences at the binding must come before any use there. Pair
them with the exact loss on the owner's Some leg. Neither a binding
declaration nor a later reborrow supplies either side of the move.
"""
from rv3_contact import column, qualifier, resolved_use
from rv3_link_payloads import agreement
from rv3_link_variants import binding, selected
from rv3_literals import pattern_row
from rv3_observe import only, quote
from rv3_transfers import noncopy, using


def matched(b, i, n):
    e = b.events[n]
    p = e["place"]
    k = b.events[i]["place"]["local"]
    l = p["local"]
    if (not noncopy(e) or p["projection"] != [dict(downcast=1), dict(field=0)]
            or not b.root(l) or not b.root(k) or b.body != b.owner or only(j for j in b.defs[k] if not b.events[j]["place"]["projection"]) != i
            or b.events[i]["successor"] is not None or b.events[i]["unsize_slice"]):
        return
    v = binding(b, i, n)
    if (not v or not v["ref"] or v["immutable_ref"] or v["copy_type"] or not v["ty"].startswith("&mut ")
            or b.v[l]["ty"] != "std::option::Option<" + v["ty"] + ">" or b.v[l]["copy_type"]
            or v["source"]["span"] != b.site(i)["span"]):
        return
    pat = v["pattern"]
    d = b.d
    span = tuple(pat["span"])
    if d.source[slice(*span)].decode() != "Some(" + b.root(k) + ")":
        return
    test = only(h for h in d.hir["test"] if h[4] == b.body and h[6:8] == span
                and h[2] == h[3] == pat["line"] and h[7] < h[10] < h[11] == h[1])
    if not test or not resolved_use(b, l, list(test[10:12]), True):
        return
    use = only(u for u in d.hir["use"] if u[4] == b.body and u[:2] == test[10:12] and u[-1] == b.root(l))
    leg = only(tag for (body, tag), scope in d.legs.items() if body == b.body and scope[-1] == "if"
               and tag.endswith(".0") and scope[8:10] == test[:2] and scope[0] >= test[1])
    if use and leg:
        return l, k, use, leg


def linked(b, m, key):
    """A reused handle can have a token on the method receiver only.

    Check the unique HIR use of this pattern variable, the segment
    joining the two lines and the method dot on that same binding.
    Require the use to be unambiguously linked to this one column.
    """
    h = m.handle
    d = b.d
    if d.columns.get(h) != key.name or m.column != key.name:
        return False
    if (key.start, key.stop) in d.tokens[h]:
        return column(b, key.local, m) == key.name
    # A column shared by pattern bindings with no linked definition
    # tokens needs this second proof. Reject partial disagreement.
    keys = [k for k in d.declared[h] if k.body == b.body and k.name == key.name]
    if (len(keys) < 2 or key not in keys or any((k.start, k.stop) in d.tokens[h] for k in keys)
            or h in b.addressed or b.binding(m, h) or key.line != m.line or m.lane
            or sum(v.line == m.line and v.body == b.body for v in d.bindings[key.name]) != 1):
        return False
    use = only(u for u in d.hir["use"] if u[4:7] == (b.body, key.start, key.stop))
    if (not use or use[-1] != key.name or use[2] != use[3] or use[2] <= key.line
            or d.source[slice(*use[:2])].decode() != key.name
            or only(c for c, tokens in d.tokens.items() if use[:2] in tokens) != h):
        return False
    arg = only(a for a in d.hir["argument"] if a[:5] == use[:5] and a[-1] == 0)
    app = arg and only(a for a in d.hir["application"] if a[4:6] == arg[4:6] and a[-1] == "method")
    if not app or app[0] != use[0] or app[2:4] != use[2:4]:
        return False
    for role, start in (("bracket", key.line), ("dot", use[2]), ("call", use[2])):
        leg = only(t.m for t in b.lines[start] if t.m.role == role and t.m.handle == h)
        if (not leg or leg.binding != key or leg.column != key.name or leg.symbols != m.symbols
                or leg.end != use[2] or leg.endpoints != m.endpoints or leg.lane):
            return False
    return True


def fixed(b, n, l, t):
    m = t.m
    key = m.binding
    if (m.role == "dot" and m.line == m.end and m.endpoints == (m.handle, None)
            and key and key.local == l and key.body == b.body and key.name == b.root(l)
            and not m.symbols[1] and m.symbols[0].partition("@")[0] == key.name
            and pattern_row(b, n, m)
            and b.d.by_definition.get((b.body, key.start, key.stop)) == key
            and linked(b, m, key)):
        return key


def losses(b, n, l, use, leg):
    for t in b.participants[l]:
        m = t.m
        if m.lane != leg or not (owner := fixed(b, n, l, t)):
            continue
        data = selected(b, n, owner)
        if (not data or data[:2] != ((), "the Some part of ") or len(data[2]) != 2
                or use[5:7] != (owner.start, owner.stop) or use[:2] not in b.d.tokens[m.handle]):
            continue
        disc = data[2][1]
        site = b.site(disc)
        if (b.events[disc]["op"] != "Discriminant" or site["macros"] or site["span"] != site["callsite"]
                or site["span"] != list(use[:2])):
            continue
        name = owner.name
        label = "the Some part of " + name
        lost = t.match(quote(f"moving {label} out means you can’t use {name} as a whole."),
                       [quote(label + " moved out."), quote(f"You can’t use {name} as a whole.")],
                       context=qualifier(b, n))
        if agreement(t, lost) == "In the Some arm, ":
            yield label, lost, data[2]


def receipts(b, i, k, label):
    for t in b.participants[k]:
        m = t.m
        key = fixed(b, i, k, t)
        if not key or m.lane or [key.start, key.stop] != b.site(i)["span"]:
            continue
        name = key.name
        full = [f"{name} now holds a mutable reference.", f"{name} receives the value moved from {label}."]
        brief = [f"{name} gets a mutable reference.", f"Store the value moved from {label} in {name}."]
        hit = t.match(list(map(quote, full)), list(map(quote, brief)), context=qualifier(b, i))
        if (agreement(t, hit) == "In the Some arm, " and hit[1:] == ([0, 2], [0, 2])
                and all(sum(stripped == words[1] for _, stripped in seq) == 1
                        for seq, words in zip(t.words, (full, brief), strict=True))):
            yield hit


def transfer(b, n, lost, hit, label, name):
    left, right = [b.by_target[q[0]].m for q in (lost, hit)]
    for t in b.lines[right.line]:
        m = t.m
        if (m.role != "arrow" or m.endpoints != (left.handle, right.handle)
                or m.symbols != (left.symbols[0], right.symbols[0])
                or b.binding(m, left.handle) != left.binding or b.binding(m, right.handle) not in (None, right.binding)
                or m.lane or m.end != m.line or not pattern_row(b, n, m)):
            continue
        tail = label + " to " + name + "."
        moved = t.match(quote("move from the mutable reference in " + tail),
                        quote("move from " + tail), context=qualifier(b, n))
        if agreement(t, moved) == "In the Some arm, ":
            yield moved


def option_references(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or b.rows[n]["rule"] or b.reasons[n] or b.rows[i]["rule"] or b.reasons[i]:
            continue
        data = matched(b, i, n)
        if data:
            l, k, use, leg = data
            if loss := only(losses(b, n, l, use, leg)):
                label, lost, via = loss
                if hit := only(receipts(b, i, k, label)):
                    if only(transfer(b, n, lost, hit, label, b.root(k))):
                        # Each dot states its own effect. The arrow must
                        # agree even for a repeated handle whose binding is
                        # resolved on the specific dot and method segment.
                        b.record([i, n], [lost, hit], "mutable reference moved from Some into its binding", via=via)
