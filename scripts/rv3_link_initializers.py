"""One named binding initialized by a direct move or copy of another.

The source is read at its written expression. If a let spans further
rows, the recipient can name the end of that declaration explicitly.
The two events and the timing have to agree on that same expression.
"""
from rv3_borrows import erased, mut_required
from rv3_contact import anchors, column, on_site, qualifier, ref_kind, resolved_use
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import consequence, noncopy, read_phrase, type_label, using


def initializer(b, i, n):
    write, read = b.events[i], b.events[n]
    src, dst = read["place"], write["place"]
    if src == dst or src["projection"] or dst["projection"] or read["fields"] or write["fields"]:
        return
    l, k = src["local"], dst["local"]
    v, w = b.v[l], b.v[k]
    pat = w.get("pattern")
    site = b.site(n)
    if (not b.root(k) or not b.root(l) or v["guard_ref"] or w["guard_ref"] or not w["user"]
            or not pat or site != b.site(i) or site["macros"] or site["callsite"] != site["span"]
            or pat["macros"] or pat["span"] != pat["callsite"] or v["ty"] != w["ty"]
            or erased(write["type"]) != w["ty"] or erased(read["type"]) != v["ty"]
            or v["copy_type"] != w["copy_type"] or read["copy_type"] != v["copy_type"]
            or ref_kind(v) != ref_kind(w) or not resolved_use(b, l, site["span"], True)):
        return
    if read["copy_type"]:
        if read["k"] != "Copy" or read["move_out"] or ref_kind(v) == "mutable":
            return
    elif not noncopy(read) or ref_kind(v) == "immutable":
        return
    a, z = site["span"]
    # A later assignment to a previously declared place is different.
    # So is a read of a second binding sharing this spelling and row.
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and list(h[10:12]) == pat["span"] and h[6] <= h[10] < h[11] < h[0] <= a < z <= h[1] <= h[7])
    if (not decl or only(j for j in b.defs[k] if b.events[j]["place"] == dst
                         and b.site(j)["callsite"] == site["callsite"]) != i):
        return
    return decl, l, k


def destination(b, k, t, decl):
    m = t.m
    key = m.binding
    if (not key or key.body != b.body or key.local != k or b.d.decls.get(key) != decl[6:10]
            or m.endpoints != (m.handle, None) or m.end != m.line
            or not decl[10] <= key.start < key.stop <= decl[11]):
        return False
    return bool(only(h for h in b.d.hir["definition"] if h[4] == b.owner
                     and h[:2] == (key.start, key.stop) and h[-1] == key.name))


def receipt(b, i, n, t, src, dst, kind, end):
    read = b.events[n]
    ctx = qualifier(b, i)
    what = "a mutable reference moved from " + src if kind == "mutable" else read_phrase(b, n, src)
    if not what:
        return
    if end > t.m.line:
        label = only(row for row, physical in b.d.physical.items() if physical == end)
        if label:
            tail = what + " once the let ends on L" + str(label) + "."
            return t.match(quote(dst + " holds " + tail), quote(dst + " gets " + tail), context=ctx)
        return
    if end != t.m.line:
        return
    direct = t.match(quote(dst + " now holds " + what + "."), quote(dst + " gets " + what + "."), context=ctx)
    if direct:
        return direct
    info = "a copy of " + src if read["copy_type"] else "the value moved from " + src
    explain = quote(dst + " receives " + info + ".")
    brief = "[Ss]" + quote("tore " + info + " in " + dst + ".")
    if read["type"] == "std::string::String":
        pair = t.match([quote(dst + " now owns a String."), explain],
                       [quote(dst + " owns a String."), brief], context=ctx)
        if pair:
            return pair
    return t.match(explain, brief, context=ctx)


def loss(b, n, key, src, dst, line):
    hit = consequence(b, n, src, dst, line)
    if hit:
        return hit
    e = b.events[n]
    if e["type"] != "std::string::String" or not e["repr"]["glue"]:
        return
    for t, label in anchors(b, key.local):
        if (t.m.binding != key or label != src or not on_site(b, n, t.m)
                or not mut_required(b, t.m, e["place"])):
            continue
        lead = "String isn’t Copy, so " + src
        hit = t.match([quote(lead + "’s value moves to " + dst + "."),
                       quote("You can’t use " + src + " until you assign it a new value.")],
                      [quote(lead + " moves to " + dst + "."), quote("Unusable until reassigned.")],
                      context=qualifier(b, n))
        if hit:
            return hit


def typed_loss(b, n, key, src, dst, path):
    """Transfers naming a non-Copy type or allowing later reassignment."""
    e = b.events[n]
    v = b.v[key.local]
    if (not noncopy(e) or e["place"]["projection"] or v["copy_type"]
            or v["needs_drop"] != e["repr"]["glue"] or v["ty"] != erased(e["type"])
            or path == "On this path, "):
        return
    a, z = b.site(n)["span"]
    if not path and any(owner == b.owner and leg[0] <= a < z <= leg[1]
                        for (owner, _), leg in b.d.legs.items()):
        return
    noun = type_label(v["ty"])
    for t, name in anchors(b, key.local):
        m = t.m
        if name != src or m.binding != key or not on_site(b, n, m):
            continue
        mutable = mut_required(b, m, e["place"])
        if mutable:
            later = quote(f"You can’t use {name} until you assign it a new value.")
            short = quote("Unusable until reassigned.")
            what = "resource" if v["needs_drop"] else "value"
            hit = t.match([quote(f"{name}’s {what} has moved to {dst}."), later],
                          [quote(f"{name} moved to {dst}."), short], context=qualifier(b, n))
            if hit and agreement(t, hit) == path:
                return hit
        elif noun in ("tuple", "array"):
            later = quote(f"You can’t use {name} after this.")
            short = quote("Unusable.")
        else:
            continue
        if not noun or noun in ("unit value", "String"):
            continue
        head = "This " + noun + ("" if noun in ("tuple", "array") else " value")
        stem = head + " isn’t Copy, so " + name
        hit = t.match([quote(stem + f"’s value moves to {dst}."), later],
                      [quote(stem + f" moves to {dst}."), short], context=qualifier(b, n))
        if hit and agreement(t, hit) == path:
            return hit


def direct(b, i, n, decl, l, k):
    kind = ref_kind(b.v[l])
    read = b.events[n]
    moved = noncopy(read)
    task = "[Mm]ove" if moved else "[Cc]opy"
    for a in b.overlays[1, k]:
        m = a.m
        src, dst = column(b, l, m, 0), column(b, k, m, 1)
        if (not src or not dst or m.role != "arrow" or m.line != m.end or not on_site(b, n, m)
                or tuple(b.d.columns.get(h) for h in m.endpoints)
                != tuple(word.partition("@")[0] for word in m.symbols)):
            continue
        source = b.binding(m, m.endpoints[0])
        if not only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == b.site(n)["span"]
                    and h[5:7] == (source.start, source.stop) and h[-1] == source.name):
            continue
        if any(j != i and written_row(b, j) == m.line and (r := using(b, j)) is not None
               and b.events[r]["place"] == read["place"] and on_site(b, r, m) for j in b.defs[k]):
            continue
        part = "the " + kind + " reference in " if kind else ""
        tail = quote(src + " to " + dst + ".")
        hit = a.match(task + " from " + part + tail, task + " from " + tail, context=qualifier(b, n))
        path = agreement(a, hit)
        if path is None:
            continue
        for t, name in anchors(b, k):
            if (name != dst or t.m.handle != m.endpoints[1] or not destination(b, k, t, decl)
                    or t.m.binding != b.binding(m, t.m.handle) or not on_site(b, i, t.m)
                    or path == "On this path, " and not t.m.lane):
                continue
            received = receipt(b, i, n, t, src, dst, kind, decl[9])
            if agreement(t, received) != path:
                continue
            refs = [hit, received]
            reason = "named transfer before end of let" if decl[9] > m.line else "named let transfer"
            if moved:
                effect = loss(b, n, source, src, dst, m.line)
                if not effect:
                    effect = typed_loss(b, n, source, src, dst, path)
                    reason = "named let move with source consequence"
                if not effect:
                    continue
                start = b.by_target[effect[0]]
                if (start.m.role != "dot" or start.m.binding != source or start.m.handle != m.endpoints[0]
                        or start.m.endpoints != (start.m.handle, None) or start.m.line != start.m.end
                        or not on_site(b, n, start.m) or agreement(start, effect) not in (path, "")):
                    continue
                refs.append(effect)
            b.record([i, n], refs, reason)
            return


def initializers(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or (b.reasons[i] and b.reasons[n]):
            continue
        if b.events[n]["k"] == "Copy" and b.events[n]["place"]["projection"] == ["deref"]:
            from rv3_link_pointer_copies import pointer_copy
            pointer_copy(b, i, n)
        if data := initializer(b, i, n):
            direct(b, i, n, *data)
