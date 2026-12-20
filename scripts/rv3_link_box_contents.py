"""Moving a complete value out of a Box.

The arrow must name *box, and the state starting there must separately
report the lost whole use. Use the independent layout at this
binding to select the permitted state clause. A call through a
private slot and a let binding have different destination proofs.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier, resolved_use
from rv3_link_branch_products import record
from rv3_link_consumed import destinations
from rv3_link_initializers import destination, receipt
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path, written_row
from rv3_transfers import arrow_phrase, noncopy, using


def boxed(b, i):
    return payload(b, i, nominal=False)


def payload(b, i, *, nominal):
    n = using(b, i)
    if n is None:
        return
    e = b.events[n]
    p = e["place"]
    if p["projection"] != ["deref"] or e["fields"] or not noncopy(e):
        return
    l = p["local"]
    v = b.v[l]
    ty = erased(e["type"])
    if (not b.root(l) or v["guard_ref"] or v["ref"] or v["copy_type"] or not v["needs_drop"]
            or v["ty"] != "std::boxed::Box<" + ty + ">"):
        return
    if nominal:
        # A non-Copy payload need not have drop glue. A generic name
        # cannot supply a known layout. Validate the actual local below.
        if not ty.isidentifier() or not (e["repr"]["glue"] or e["repr"]["plain"]):
            return
    elif not (ty in ("std::string::String", "(std::string::String, i32)")
              or ty.startswith("std::boxed::Box<") and ty.endswith(">")):
        return
    w = b.events[i]
    k = w["place"]["local"]
    out = b.v[k]
    site = b.site(n)
    if (k == l or w["place"]["projection"] or w["successor"] is not None or w["fields"]
            or w["unsize_slice"] or w["type"] != e["type"] or w["repr"] != e["repr"]
            or not nominal and not e["repr"]["glue"]
            or e["repr"]["glue"] != out["needs_drop"] or out["ty"] != ty
            or out["ref"] or out["guard_ref"] or out["copy_type"]
            or site["macros"] or site["lowering"] or site != b.site(i) or site["callsite"] != site["span"]
            or b.source(n) != "*" + b.root(l) or not resolved_use(b, l, site["span"], False)
            or only(j for j in b.users[l] if b.events[j]["k"] == "Move"
                    and written_row(b, j) == written_row(b, n)) != n):
        return
    return n, l, k


def source(b, n, l, m):
    label = column(b, l, m, 0)
    handle = m.endpoints[0]
    key = b.binding(m, handle)
    if (not label or not key or m.symbols[0].partition("@")[0] != label
            or m.role != "arrow" or m.line != m.end or m.lane or not on_site(b, n, m)):
        return
    x, y = b.site(n)["span"]
    ref = (x + 1, y)
    loc = (key.start, key.stop)
    name = b.root(l)
    toks = b.d.tokens.get(handle, ())
    if (key.name != name or ref not in toks or loc not in toks
            or not only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == ref
                        and u[5:7] == loc and u[-1] == name)
            or not only(d for d in b.d.hir["definition"] if d[4] == b.owner
                        and d[:2] == loc and d[-1] == name)):
        return
    return label


def state(b, n, l, m, name, cue):
    from rv3_box_layout import payload_size

    size = payload_size(b, dict(local=l, projection=[]))
    if type(size) is not int:
        return
    key = b.binding(m, m.endpoints[0])
    left = ["The contents of " + name + " were moved out.",
            "You can’t read " + name + ", but it still owns its allocation."]
    right = ["Contents were moved out of " + name + ".", "No whole use.", "Allocation still owned."]
    if not size:
        left[1] = "You can’t read " + name + ", but you still own the Box."
        right[2] = "You still own the Box."
    # A branch can draw both sides of a stroke. Require agreement on
    # every reachable copy, on the one leg containing the use.
    group = [s for s, _ in b.d.strokes if s.hit and s.handle == m.endpoints[0] and s.end > m.line]
    strokes = [s for s in group if s.line == m.line]
    if (not strokes or len({(s.end, s.lane) for s in strokes}) != 1
            or any(s.lane == strokes[0].lane and s.end == strokes[0].end and s.line != m.line
                   for s in group)):
        return
    hits = []
    for s in strokes:
        t = only(t for t in b.participants[l] if t.m.id == s.id)
        if not t:
            return
        q = t.m
        if (q.line != m.line or q.end != s.end or not on_site(b, n, q) or q.lane != s.lane
                or q.role != ("branch_line" if q.lane else "line") or q.lane and not cue
                or q.handle != m.endpoints[0] or q.endpoints != (q.handle, None)
                or q.symbols != (m.symbols[0], "") or column(b, l, q) != name or q.binding != key
                or q.words != [" ".join(left), " ".join(right)]):
            return
        hit = t.match(list(map(quote, left)), list(map(quote, right)))
        if not hit:
            return
        hits.append(hit)
    return hits


def delivered(b, i, n, k, m):
    p = b.events[i]["place"]
    if not b.scratch(k) or m.endpoints[1] is not None:
        return
    a = sole(b, i, READS)
    if a is None:
        return
    r = b.events[a]
    w = b.events[i]
    if (not noncopy(r) or r["op"] != "Call" or r["place"] != p or r["fields"] or not r["ordinal"]
            or r["type"] != w["type"] or r["repr"] != w["repr"]
            or b.definition(a) != i or not path_to(b, i, a)):
        return
    c = call(b, a)
    slot = r["ordinal"]
    if (not c or not ordinary(b, c) or c.args.get(slot) != a
            or not on_site(b, a, m) or b.site(a) != c.site
            or c.block["arguments"][slot - 1] != b.site(n)):
        return
    glyph = only(t.m for t in b.lines[m.line] if t.m.role == "fn" and t.m.end == m.line
                 and t.m.endpoints == m.endpoints and t.m.symbols == m.symbols and not t.m.lane)
    if (not glyph or c.written[6:8] not in b.d.tokens.get(glyph.handle, ())
            or glyph.words != [m.symbols[1]] * 2 or c.written[8] != m.line):
        return
    for fn, goal in destinations(b, c, slot, n):
        if fn == m.symbols[1]:
            yield goal, [a], [c.result], None


def received(b, i, n, k, m, src):
    v = b.v[k]
    pat = v.get("pattern")
    name = column(b, k, m, 1)
    if not name or not v["user"] or not pat or pat["macros"] or pat["span"] != pat["callsite"]:
        return
    h = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and list(h[10:12]) == pat["span"]
             and list(h[:2]) == b.site(n)["span"] and h[8] == h[9] == m.line)
    if not h or m.symbols[1].partition("@")[0] != name:
        return
    for t, dst in anchors(b, k):
        d = t.m
        if (dst != name or d.handle != m.endpoints[1] or d.symbols[0] != m.symbols[1]
                or not dot(b, i, d) or not destination(b, k, t, h)
                or (d.binding.start, d.binding.stop) not in b.d.tokens.get(d.handle, ())):
            continue
        hit = receipt(b, i, n, t, src, name, None, m.line)
        if b.events[n]["type"] == "(std::string::String, i32)":
            hit = t.match([quote(name + " now holds a tuple."),
                           quote(name + " receives the value moved from " + src + ".")],
                          [quote(name + " holds a tuple."),
                           quote("Store the value moved from " + src + " in " + name + ".")],
                          context=qualifier(b, i))
        if hit:
            yield name, [], [], (hit, agreement(t, hit))


def evidence(b, i, n, l, k):
    for t in b.overlays[0, l]:
        m = t.m
        name = source(b, n, l, m)
        if not name:
            continue
        src = "*" + name
        offers = received(b, i, n, k, m, src) if b.root(k) else delivered(b, i, n, k, m)
        for goal, extra, via, dest in offers:
            hit = t.match(*arrow_phrase(b, n, src, goal), context=qualifier(b, n))
            cue = agreement(t, hit)
            if (cue in (None, "On this path, ") or dest and dest[1] != cue
                    or extra and not check_path(b, extra[0], m, cue)):
                continue
            lost = state(b, n, l, m, name, cue)
            if lost:
                yield [hit, *lost, *([dest[0]] if dest else [])], extra, via


def box_contents(b):
    for i in b.kind["Assignment"]:
        data = boxed(b, i)
        if data and (proof := only(evidence(b, i, *data))):
            hits, extra, via = proof
            record(b, [data[0], i, *extra], hits, "move from Box with loss of whole use", via)
