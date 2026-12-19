"""Visible receipts at parameters with no whole-variable binding.

Use the MIR entry, declared argument place and the HIR pattern's exact
position. A conventional column must meet the drawn axis. A closure
frame instead needs the enclosing construction of this particular body.
"""
from rv3_borrows import erased
from rv3_captures import closure_at
from rv3_contact import indefinite
from rv3_link_environments import destination
from rv3_observe import Body, only, quote
from rv3_paths import written_row


def pattern(b, n):
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    v = b.v[l]
    src = v["source"]
    row = src["line"]
    if (q["k"] != "Parameter" or q["at"] != [0, 0] or p["projection"] or b.rows[n]["rule"]
            or only(b.peers(q["at"], "Parameter", p)) != n or not v["arg"] or v["user"] or v.get("names")
            or src["macros"] or src["callsite"] != src["span"] or v["ref"] != v["ty"].startswith("&")
            or v["ref"] and (v["immutable_ref"] == v["ty"].startswith("&mut ")
                           or v["copy_type"] != v["immutable_ref"])):
        return
    closure = b.raw["kind"] == "Closure"
    pos = l - int(closure)
    x, y = src["span"]
    h = only(r for r in b.d.hir["parameter"] if r[4:] == (b.body, pos - 1))
    if (pos < 1 or not 0 <= x < y <= len(b.d.source) or not h or h[:4] != (x, y, row, row)
            or only(r for r in b.d.hir["parameter"] if r[2:4] == (row, row) and r[5] == pos - 1) != h):
        return
    text = b.d.source[x:y].decode()
    bindings = [r for r in b.d.hir["definition"] if r[4] == b.body and x <= r[0] < r[1] <= y]
    if text == "_" and bindings:
        return
    return pos, row, text


def frame(b, row):
    """The frame belongs to a unique literal with this receiver and DefId."""
    d = b.d
    if b.body == b.owner or not b.v[1]["arg"]:
        return
    h = only(r for r in d.hir["closure"] if r[2] == row)
    if not h or not h[0] == b.raw["source"]["span"][0] < b.raw["source"]["span"][1] <= h[1]:
        return
    if not only(r for r in d.hir["body"] if r[4] == b.body and h[0] < r[0] < r[1] <= h[1]):
        return
    parent = Body(d, d.bodies[b.owner], b.target)
    i = only(j for j in parent.kind["Assignment"] if closure_at(parent.events[j]) == b.body)
    if i is None:
        return
    e = parent.events[i]
    site = parent.site(i)
    k = e["place"]["local"]
    v = b.v[1]
    prefix = ("&" if v["immutable_ref"] else "&mut ") if v["ref"] else ""
    if (e["op"] != "Aggregate" or e["place"]["projection"] or only(parent.defs[k]) != i
            or site["macros"] or site["span"] != site["callsite"] or tuple(site["span"]) != h[:2]
            or parent.v[k]["ty"] != erased(e["type"]) or v["ty"] != prefix + parent.v[k]["ty"]):
        return
    dest = destination(parent, i)
    if not dest:
        return
    symbol = "closure"
    if dest[0] is not None:
        span = parent.v[k]["source"]["span"]
        symbol = parent.root(k)
        key = only(r for r in d.hir["definition"] if r[4] == parent.body
                   and span[0] <= r[0] < r[1] == span[1] and r[-1] == symbol)
        if (not symbol or not key or d.source[span[0]:key[0]].strip() not in (b"", b"mut")
                or not only(r for r in d.hir["initializer"] if r[4] == parent.body
                            and r[:2] == h[:2] and list(r[10:12]) == span)):
            return
    if dest[1]:
        yield symbol, "Body of the closure passed to " + dest[1].function + "."
    line = only(x for x, y in d.physical.items() if y == row)
    if line:
        yield symbol, "Body of the closure on line " + str(line) + "."


def header(d, label, key, y):
    """Compare headings in the vertical section of the actual mark."""
    prior = [(float(e.get("y")), e.get("data-hash")) for e in d.panel.iter()
             if e.get("data-rv-kind") == "header" and e.get("y") and float(e.get("y")) < y
             and d.columns.get(e.get("data-hash")) == label]
    if prior:
        last = max(height for height, _ in prior)
        return only(h for height, h in prior if height == last) == key


def column(b, m, pos):
    """Cross-check the numbered header against the actual dot or arrowhead."""
    label = f"(parameter {pos})"
    if m.role == "dot":
        key = m.handle
        if (m.column != label or m.endpoints != (key, None)
                or m.symbols[0].partition("@")[0] != label or m.symbols[1]):
            return
    elif m.role == "arrow":
        key = m.endpoints[1]
        if (m.handle or m.endpoints[0] is not None or m.symbols[0] != "caller"
                or m.symbols[1].partition("@")[0] != label):
            return
    else:
        return
    d = b.d
    x = d.axes.get(key)
    if x is None or d.columns.get(key) != label or key in d.chosen or d.declared.get(key):
        return
    # The ID only locates the observed SVG node. Do not decode it.
    node = only(e for e in d.panel.iter() if e.get("data-rv-id") == m.id)
    if node is None:
        return
    if m.role == "dot":
        dot = only(e for e in node.iter() if e.get("cx"))
        if (dot is not None and dot.get("cy") and float(dot.get("cx")) == x
                and header(d, label, key, float(dot.get("cy")))):
            return key
    else:
        shape = only(e for e in node.iter() if e.tag.endswith("polygon") and e.get("points"))
        if shape is None:
            return
        pts = sorted(tuple(map(float, p.split(","))) for p in shape.get("points").split())
        if len(pts) != 3 or any(len(p) != 2 for p in pts):
            return
        (tip, y), (a, lo), (z, hi) = pts
        if x < tip < a == z and tip - x < a - tip and lo < y < hi and header(d, label, key, y):
            return key


def attached(b, i, m):
    if (m.binding or m.lane or m.line != m.end or not m.hit or not (slot := pattern(b, i))):
        return
    pos, row, text = slot
    if b.raw["kind"] == "Closure":
        if (m.role == "closure_frame" and not m.column and not m.handle and m.line == row
                and m.endpoints == (None, None)
                and any(m.symbols == (name, "") for name, _ in frame(b, row))):
            return "closure frame"
    else:
        return column(b, m, pos)


def uncued(m, words, j, size):
    return not any(cue for cue, _ in words[j:j + size])


def entries(b, i, slot):
    pos, row, text = slot
    closure = b.raw["kind"] == "Closure"
    v = b.v[b.events[i]["place"]["local"]]
    desc = indefinite(v)
    suffix = [quote("The _ pattern binds no name.")] if text == "_" else []
    if closure:
        if text not in ("_", "()") or text == "()" and v["ty"] != "()":
            return
        noun = "()" if text == "()" else desc
        forms = []
        for _, intro in frame(b, row):
            words = [quote(intro), quote(f"The closure receives {noun} as argument {pos}."), *suffix]
            forms.append((words, words))
    else:
        forms = [([quote(f"The caller passes {desc} as parameter {pos}."), *suffix],
                  [quote(f"Parameter {pos} receives {desc}."), *suffix])]
    for t in b.lines[row]:
        if not (h := attached(b, i, t.m)):
            continue
        for full, short in forms:
            hit = t.match(full, short, context=uncued)
            if hit and all(j == 0 and seq.count(seq[j]) == 1 for seq, (j, _) in zip(t.words, hit[1:], strict=True)):
                yield h, hit


def unused(b, i, n, pos, h):
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    block = b.blocks[q["at"][0]]
    if (not b.v[l]["ref"] or not q.get("unused_entry") or q.get("successor") or b.users[l] or b.defs[l]
            or block["end"] != q["at"] or block["cleanup"] or not block["real"] or block["targets"]
            or only(j for j in b.kind["CallerBoundary"] if b.events[j]["place"] == p) != n):
        return
    for t in b.lines[written_row(b, n)]:
        m = t.m
        if attached(b, i, m) != h:
            continue
        if m.role == "closure_frame":
            phrase = quote("The closure never uses this reference.")
            hit = t.match(phrase, phrase, context=uncued)
        elif m.role == "dot":
            hit = t.match(quote(f"This function returns without using the caller’s reference in parameter {pos}."),
                          quote(f"Leave parameter {pos} unused."), context=uncued)
        else:
            continue
        if hit and all(seq.count(seq[j]) == 1 for seq, (j, _) in zip(t.words, hit[1:], strict=True)):
            yield hit


def numbered(b):
    for i in b.kind["Parameter"]:
        if b.reasons[i] or not (slot := pattern(b, i)):
            continue
        evidence = list(entries(b, i, slot))
        if len({h for h, _ in evidence}) != 1:
            continue
        h, hit = evidence[0]
        rows = {slot[1]: "numbered HIR parameter pattern"}
        b.record([i], [hit], "incoming value at a numbered parameter", rows=rows, numbered=i)
        if not b.reasons[i]:
            continue
        for n in b.kind["CallerBoundary"]:
            if (b.events[n]["place"] != b.events[i]["place"] or b.rows[n]["rule"] or b.reasons[n]):
                continue
            end = only(unused(b, i, n, slot[0], h))
            if end:
                b.record([n], [hit, end], "unused numbered reference at return", via=[i], rows=rows, numbered=i)
