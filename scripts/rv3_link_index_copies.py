"""Copies into a subscript and out of indexed storage.

The named key supplies slot 2. A selected value, by contrast, is a
read through the reference returned on the success edge of Index.
Check each direction independently, including the receiver and key
spans and the visible subscript. Neither claim covers the other.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier, resolved_use
from rv3_link_branch_products import record
from rv3_link_index import displayed_index, subscript
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import paired, subject
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_transfers import using


def supplied(b, q, c):
    j = c.args[2]
    i = b.definition(j)
    n = using(b, i) if i is not None else None
    if n is None:
        return
    w, read, moved = b.events[i], b.events[n], b.events[j]
    l = read["place"]["local"]
    k = b.root(l)
    v = b.v[w["place"]["local"]]
    if (not k or read["k"] != "Copy" or not read["copy_type"] or read["move_out"]
            or read["place"]["projection"] or read["fields"] or w["fields"] or moved["fields"]
            or b.v[l]["ty"] != "usize" or not b.v[l]["copy_type"] or b.v[l]["guard_ref"]
            or v["ty"] != "usize" or not v["copy_type"] or read["type"] != "usize"
            or w["type"] != "usize" or moved["place"] != w["place"] or not moved["copy_type"]
            or moved["ordinal"] != 2 or b.site(n) != b.site(i) or b.site(j) != c.site
            or b.site(i) != c.block["arguments"][1] or b.source(i) != k
            or not resolved_use(b, l, list(q.op[10:12]), True)):
        return
    p = b.events[q.loan]["place"]
    if (p["projection"] not in ([], ["deref"]) or not resolved_use(b, p["local"], list(q.op[6:8]), True)
            or q.text != b.root(p["local"]) + "[" + k + "]"):
        return
    receiver = only(t.m for t in b.participants[p["local"]] if dot(b, q.loan, t.m)
                    and subject(b, q.loan, t.m) and t.m.line == q.op[2])
    if not receiver:
        return
    for t in b.overlays[0, l]:
        m = t.m
        h = m.endpoints[0]
        if (m.role != "arrow" or m.endpoints[1] is not None or m.line != m.end
                or not h or q.op[10:12] not in b.d.tokens[h] or column(b, l, m, 0) != k
                or m.symbols[0].partition("@")[0] != k or m.symbols[1] != c.function
                or not on_site(b, n, m) or not on_site(b, q.result, m)):
            continue
        key = b.binding(m, h)
        if (not key or not only(u for u in b.d.hir["use"] if u[4:7] == (b.owner, key.start, key.stop)
                               and u[-1] == key.name and u[:2] == q.op[10:12])):
            continue
        glyph = only(s.m for s in b.lines[m.line] if s.m.role == "fn" and s.m.endpoints == m.endpoints
                     and s.m.symbols == m.symbols and s.m.lane == m.lane and s.m.end == m.end)
        expr = displayed_index(b, q, m)
        if not glyph or glyph.words != [expr, expr]:
            continue
        hit = t.match(quote(f"{expr} uses a copy of {k}."), "[Cc]" + quote(f"opy of {k} for {expr}."),
                      context=qualifier(b, n))
        cue = agreement(t, hit)
        if cue not in (None, "On this path, ") and check_path(b, j, m, cue):
            yield [i, n, j], [hit], [*q.inputs(), q.result]


def selected(b, q):
    if q.mutable:
        return
    n = sole(b, q.result, {"Copy"})
    if n is None:
        return
    result = b.events[q.result]
    read = b.events[n]
    i = only(b.peers(read["at"], "Assignment"))
    if (i is None or using(b, i) != n or read["at"] != result["successor"]
            or read["place"]["projection"] != ["deref"] or not read["copy_type"]
            or read["move_out"] or read["fields"] or b.site(i) != b.site(n)
            or not result["type"].endswith(" " + read["type"])):
        return
    w = b.events[i]
    l = w["place"]["local"]
    v = b.v[l]
    ty = erased(read["type"])
    if (w["place"]["projection"] or w["fields"] or not v["copy_type"] or v["ty"] != ty
            or erased(w["type"]) != ty or erased(result["type"]) != "&" + ty or v["needs_drop"]
            or b.site(i)["macros"] or b.site(i)["span"] != list(q.op[:2])
            or b.site(i)["span"] != b.site(i)["callsite"] or b.source(i) != q.text):
        return
    return i, n, l


def returned(b, q, i, src, glyph, label):
    a = b.events[q.loan]["place"]
    l = a["local"]
    if (b.raw["kind"] not in ("Fn", "AssocFn") or a["projection"] not in ([], ["deref"])
            or q.op[6:8] not in b.d.tokens[src.m.handle] or not resolved_use(b, l, list(q.op[6:8]), True)
            or label.lstrip("*") != b.root(l) or not q.text.startswith(b.root(l) + "[")):
        return
    action = "reborrow" if a["projection"] else "borrow"
    loan = paired(b, q.loan, glyph, quote(f"Rust {action}s {label} immutably for {q.text}."),
                  quote(f"Immutable {action} of {label} for {q.text}."))
    cue = agreement(glyph, loan)
    if (not loan and a["projection"] and b.v[l]["arg"]
            and all(sum(q.text in phrase for _, phrase in seq) == 1 for seq in src.words)):
        # Another arm may call a method of the same receiver on this
        # line. Both the issue and the exact copy must name this arm.
        loan = paired(b, q.loan, src, "[Tt]" + quote(f"he immutable borrow of {label} starts here."),
                      quote(f"{label} borrowed (immutable)."))
        cue = agreement(src, loan)
        if not cue:
            return
    if cue in (None, "On this path, "):
        return
    clause = quote(f"{q.text} to the return value.")
    copy = src.match("[Tt]his copies " + clause, "[Cc]opy from " + clause, context=qualifier(b, i))
    if agreement(src, copy) == cue and check_path(b, q.result, src.m, cue):
        return [loan, copy]


def named_reference(b, i, m):
    key = m.binding
    v = b.v[b.events[i]["place"]["local"]]
    pat = v.get("pattern")
    if (not key or not pat or not v["user"] or not v["ref"] or not v["immutable_ref"]
            or v["guard_ref"] or not anchored(b, m) or pat["macros"] or v["source"]["macros"]
            or not pat["span"] == pat["callsite"] == v["source"]["span"] == [key.start, key.stop]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(h for h in b.d.hir["binding"] if h[:2] == (key.start, key.stop)
                        and h[4:6] == (key.name, "ref"))):
        return
    return only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[6:10] == b.d.decls.get(key)
                and h[10:12] == (key.start, key.stop) and list(h[:2]) == b.site(i)["span"])


def received(b, q, i, l, src, label):
    a = b.events[q.loan]
    field = only(a["fields"])
    if (not field or len(a["place"]["projection"]) != 1
            or b.d.source[slice(*q.op[6:8])].decode() != label or not label.endswith("." + field)):
        return
    for t, name in anchors(b, l):
        m = t.m
        if not dot(b, i, m) or not named_reference(b, i, m):
            continue
        purpose = f" for {q.text} to supply {name}."
        start = paired(b, q.loan, src, quote(f"Rust borrows {label} immutably" + purpose),
                       "[Ii]mmutable borrow of " + quote(label + purpose))
        cue = agreement(src, start)
        if cue in (None, "On this path, "):
            continue
        dest = t.match(quote(f"{name} now holds a copy of the value selected by indexing {label}."),
                       quote(f"{name} gets a copy from indexing {label}."), context=qualifier(b, i))
        if agreement(t, dest) != cue:
            continue
        for arrow in b.overlays[1, l]:
            e = arrow.m
            if (e.role != "arrow" or e.endpoints != (src.m.handle, m.handle)
                    or e.symbols != (src.m.symbols[0], m.symbols[0]) or e.end != e.line
                    or not on_site(b, i, e) or not on_site(b, q.result, e)
                    or e.lane != m.lane or e.lane != src.m.lane):
                continue
            hit = arrow.match(quote(f"{name} gets a copy of the value selected by indexing {label}."),
                              quote(f"{name} gets a copy by indexing {label}."), context=qualifier(b, i))
            if agreement(arrow, hit) == cue:
                return [start, dest, hit]


def outputs(b, q):
    take = selected(b, q)
    if not take:
        return
    i, n, l = take
    origin = b.events[q.loan]["place"]["local"]
    for src in b.participants[origin]:
        m = src.m
        if (not dot(b, q.loan, m) or not dot(b, q.result, m) or not anchored(b, m)
                or not (label := subject(b, q.loan, m))):
            continue
        glyph = only(t for t in b.participants[origin] if t.m.role == "call"
                     and t.m.handle == m.handle and t.m.binding == m.binding and t.m.symbols == m.symbols
                     and t.m.line == m.line and t.m.lane == m.lane and t.m.words == m.words)
        if not glyph or subject(b, q.loan, glyph.m, roles=("call",)) != label:
            continue
        if l == 0:
            if hits := returned(b, q, i, src, glyph, label):
                yield [q.result, i, n], hits, list(q.inputs())
        elif hits := received(b, q, i, l, glyph, label):
            yield [q.stage, q.moved, q.result, i, n], hits, [q.loan]


def index_copies(b):
    for j in b.kind["CallResult"]:
        q = subscript(b, j)
        if not q or not same_loan(b, b.events[q.loan]):
            continue
        # Two identical subscripts on one line cannot be distinguished
        # by the same key, receiver and spelling on a single mark.
        if not only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "index"
                    and h[2:4] == q.op[2:4] and b.d.source[h[0]:h[1]].decode() == q.text):
            continue
        c = call(b, j)
        if 2 in c.args and (proof := only(supplied(b, q, c))):
            ids, hits, via = proof
            record(b, ids, hits, "copy supplied as the subscript", via)
        if proof := only(outputs(b, q)):
            ids, hits, via = proof
            record(b, ids, hits, "copy from the result of indexing", via)
