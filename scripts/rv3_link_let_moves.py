"""Whole moves in a let arm, or between bindings on shared columns.

Resolve both ends through their tokens, including the actual Path use
at the supplying expression. A delayed receipt must name the end of
this let and identify where the value came from in the same arm.
"""
from rv3_borrows import erased, mut_required
from rv3_contact import column, on_site
from rv3_link_branch_products import condition
from rv3_link_initializers import destination
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_transfers import noncopy, using


def binding(b, t, key, ref):
    m = t.m
    v = b.v[key.local]
    pat = v.get("pattern")
    token = (key.start, key.stop)
    return (m.binding == key and m.symbols[0].partition("@")[0] == m.column and not m.symbols[1]
            and v["user"] and not v["guard_ref"] and pat and not pat["macros"] and not v["source"]["macros"]
            and pat["span"] == pat["callsite"] == v["source"]["span"] == v["source"]["callsite"]
            and pat["span"][0] <= key.start < key.stop <= pat["span"][1]
            and b.d.by_definition.get((b.body, *token)) == key and anchored(b, m)
            and only(h for h in b.d.hir["definition"] if h[:2] == token
                     and h[4] == b.owner and h[-1] == key.name)
            and only(h for h in b.d.hir["binding"] if h[:2] == token
                     and h[4:6] == (key.name, "mutref" if ref else "value")))


def source(b, n, t, cue, src, dst):
    r = b.events[n]
    what = "resource" if r["repr"]["glue"] else "value"
    again = mut_required(b, t.m, r["place"])
    suffix = " until you assign it a new value" if again else ""
    short = " until reassigned" if again else ""
    return clause(t, cue, [quote(f"{src}’s {what} has moved to {dst}."),
                           quote(f"You can’t use {src}{suffix}.")],
                  [quote(f"{src} moved to {dst}."), quote(f"Unusable{short}.")])


def receipt(b, t, cue, src, dst, decl, ref, ty):
    if decl[9] == t.m.line:
        if ref:
            info = quote(f"a mutable reference moved from {src}.")
            return clause(t, cue, quote(dst + " now holds ") + info, quote(dst + " gets ") + info)
        return clause(t, cue, quote(f"{dst} receives the value moved from {src}."),
                      "[Ss]" + quote(f"tore the value moved from {src} in {dst}."))
    row = only(label for label, physical in b.d.physical.items() if physical == decl[9])
    if not row or decl[9] < t.m.line or not cue:
        return
    tail = quote(f" once the let ends on L{row}.")
    if ref:
        detail = "a mutable reference moved from " + src
    elif ty == "std::string::String":
        detail = "a String moved from " + src
    else:
        return
    head = clause(t, cue, quote(f"{dst} holds {detail}") + tail, quote(f"{dst} gets {detail}") + tail)
    if not head and not ref:
        lead = quote(dst + " owns a String") + tail
        head = clause(t, cue, lead, lead)
    part = clause(t, cue, "[Tt]" + quote(f"he value for {dst} comes from moving {src}."),
                  "[Mm]" + quote(f"ove {src} for {dst}."))
    if head and part and all(x[0] + 1 == y[0] for x, y in zip(head[1:], part[1:], strict=True)):
        return t.target, [head[1][0], 2], [head[2][0], 2]


def chain(b, n, decl, cue):
    """The source branches at the let test, before the body of the if.

    Resolve the right operand of && and the preceding successful test.
    The later comparison in the condition need not succeed.
    """
    if cue != "When Rust matches Some, ":
        return
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[6] == 0 and h[-1] == "if"
               and h[11] <= decl[6] < decl[7] <= h[12])
    if not leg:
        return
    op = only(q for q in b.d.hir["operation"] if q[4] == b.owner and q[-1] == "binary"
              and q[0] == leg[11] == q[6] and q[1] == q[11] <= leg[12]
              and q[10] < decl[6] < decl[7] < q[11] and b.d.source[q[7]:q[10]].strip() == b"&&")
    if not op or not only(v for v in b.d.hir["block"] if v == op[10:14]):
        return
    test = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[:4] == op[6:10])
    if not test:
        return
    tag = only(q for kind, name, _, _, q in outcomes(b, b.events[n]["at"][0])
               if kind == "variant" and name == "Some" and tuple(b.site(q)["span"]) == test[10:12]
               and not b.site(q)["macros"] and b.events[q]["op"] == "Discriminant")
    if tag is not None:
        return str(leg[5]) + ".0"


def located(b, j, m, lane):
    if not lane:
        return dot(b, j, m)
    return (m.role == "dot" and m.line == m.end == written_row(b, j)
            and m.endpoints == (m.handle, None) and m.lane == lane and b.d.on_branch(m)
            and any(s.role == "branch_line" and s.handle == m.handle and s.lane == lane
                    and s.line <= m.line <= s.end for s, _ in b.d.strokes))


def pair(b, i, n, a, l, k, ref):
    m = a.m
    src, dst = column(b, l, m, 0), column(b, k, m, 1)
    if (not src or not dst or src == dst or m.role != "arrow" or m.line != m.end or m.lane
            or not on_site(b, n, m) or tuple(b.d.columns.get(h) for h in m.endpoints) != tuple(s.partition("@")[0] for s in m.symbols)):
        return
    left, right = (b.binding(m, h) for h in m.endpoints)
    span = tuple(b.site(n)["span"])
    x, y = m.endpoints
    if (span not in b.d.tokens[x] or not only(h for h in b.d.hir["use"]
            if h[4] == b.owner and h[:2] == span and h[5:7] == (left.start, left.stop) and h[-1] == left.name)):
        return
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[6:10] == b.d.decls.get(right)
                and h[6] <= h[10] < h[11] < h[0] <= span[0] < span[1] <= h[1] <= h[7])
    if not decl or not b.v[k].get("pattern") or list(decl[10:12]) != b.v[k]["pattern"]["span"]:
        return
    if any(q != i and written_row(b, q) == m.line and (j := using(b, q)) is not None
           and b.events[j]["place"] == b.events[n]["place"] for q in b.defs[k]):
        return
    phrase = "[Mm]ove from "
    suffix = quote(src + " to " + dst + ".")
    hit = a.match(phrase + ("the mutable reference in " if ref else "") + suffix, phrase + suffix)
    cue = agreement(a, hit)
    if (cue in (None, "On this path, ") or not condition(b, n, m, cue)
            or not cue and span != decl[:2]):
        return
    lane = chain(b, n, decl, cue)
    if not lane and not ref and decl[9] == m.line and x in b.addressed and y in b.addressed:
        return
    ends = []
    for slot, (j, h, key, name) in enumerate(((n, x, left, src), (i, y, right, dst))):
        t = only(t for t in b.participants[key.local] if t.m.handle == h
                 and located(b, j, t.m, lane if j == n else None) and column(b, key.local, t.m) == name
                 and t.m.symbols[0] == m.symbols[slot] and binding(b, t, key, ref)
                 and condition(b, j, t.m, cue))
        if not t:
            return
        ends.append(t)
    start, end = ends
    if not destination(b, k, end, decl):
        return
    loss = source(b, n, start, cue, src, dst)
    got = receipt(b, end, cue, src, dst, decl, ref, b.v[k]["ty"])
    if loss and got:
        return [loss, hit, got]


def let_moves(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or b.reasons[i] or b.rows[i]["rule"]:
            continue
        r, w = b.events[n], b.events[i]
        if (not noncopy(r) or w["place"] == r["place"] or r["fields"] or w["fields"]
                or r["place"]["projection"] or w["place"]["projection"]
                or w["unsize_slice"] or w["successor"] is not None):
            continue
        l, k = r["place"]["local"], w["place"]["local"]
        v, u = b.v[l], b.v[k]
        site = b.site(n)
        if (not b.root(l) or not b.root(k) or v["copy_type"] or u["copy_type"]
                or not erased(r["type"]) == v["ty"] == u["ty"] == erased(w["type"])
                or not v["needs_drop"] == r["repr"]["glue"] == w["repr"]["glue"] == u["needs_drop"]
                or v["immutable_ref"] or u["immutable_ref"] or v["ref"] != u["ref"]
                or site != b.site(i) or site["macros"] or site["callsite"] != site["span"]):
            continue
        refs = only(proof for a in b.overlays[1, k] if (proof := pair(b, i, n, a, l, k, v["ref"])))
        if refs:
            b.record([i, n], refs, "let result from a resolved whole move")
