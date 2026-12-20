"""A binding's own storage close on a column with multiple declarations.

Locate the HIR binding and its initializer in the innermost block,
a loop body or a single arm. Check all reachable normal paths from
that write and all candidate uses of the same physical column.
"""
import re

from rv3_borrows import erased
from rv3_departures import routes
from rv3_link_branch_ends import decision
from rv3_link_exits import endpoint
from rv3_link_o_bindings import complete, enclosure
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_reused import from_entry
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes, written_row


def declared_action(b, t, width, slot, *, holder=False):
    """Read an action followed only by its participant's declaration.

    At a possible end the dot is on the lender. Check the holder's own
    reached mark before accepting a note about that second participant.
    A loop pattern may have a code token only at a resolved use.
    """
    from dataclasses import replace
    from rv3_contact import anchors, declaration_name
    if any(len(seq) not in (width, width+1) for seq in t.words):
        return
    if slot is None:
        return t if all(len(seq) == width for seq in t.words) else None
    origins = [a.m for a, name in anchors(b, slot) if a.m.hit and name == b.root(slot)
               and a.m.role == "dot" and a.m.endpoints == (a.m.handle, None)
               and a.m.column == name and binding(b, a.m.binding, slot)
               and b.binding(a.m, a.m.handle) == a.m.binding] if holder else [t.m]
    pair = only({(m.handle, m.binding) for m in origins})
    if not pair:
        return
    handle, key = pair
    if not key or key.local != slot or not binding(b, key, slot):
        return
    header = only(m for m in b.d.marks if m.role == "header" and m.handle == handle)
    if (not header or not header.hit or header.column != key.name
            or b.d.columns.get(handle) != key.name):
        return
    marked = any(key.name + " on L" in w for w in header.words)
    if not marked:
        return t if all(len(seq) == width for seq in t.words) else None
    selected = {label for mark in origins if
                (label := declaration_name(b, key, handle, key.name, note=mark))}
    name = only(selected)
    if (not name or b.d.declaration_headers.get(handle) != [header]
            or any(len(seq) != width+1 for seq in t.words)):
        return
    line = name[len(key.name)+1:-1]
    notes = (f"{key.name} was declared on {line}.", f"{key.name} from {line}.")
    for seq, word, note in zip(t.words, t.m.words, notes, strict=True):
        if seq[-1] != ("", note) or not word.endswith(" " + note) or word.count(note) != 1:
            return
    return replace(t, words=[seq[:-1] for seq in t.words])


def noted(b, t, key):
    """Resolve a trailing declaration sentence on a reused column.

    The action itself remains at its original positions. Check the header,
    definition and trailing receipt together, even if only one style has
    been changed or the receipt was stripped from both styles.
    """
    from rv3_contact import action, declaration_name
    m = t.m
    if not key:
        return t, None
    h = m.handle
    headers = [u for u in b.target if u.m.role == "header" and u.m.handle == h]
    marked = any(key.name + " on L" in w for u in headers for w in u.m.words)
    note = (" was declared on " in m.words[0]
            or t.words[1] and t.words[1][-1][1].startswith(key.name + " from L"))
    if not note and not marked:
        return t, key.name
    if (len(headers) != 1 or not headers[0].m.hit or key.body != b.body or m.binding != key
            or m.column != key.name or b.d.columns.get(h) != m.column or key not in b.d.declared[h]
            or not binding(b, key, key.local)):
        return None, None
    label = declaration_name(b, key, h, key.name, note=m)
    part = action(b, t, key)
    if (not label or part is t or any(not text.endswith(" " + seq[-1][1])
                                      for text, seq in zip(m.words, t.words, strict=True))):
        return None, None
    # declaration_name can cache the original headers on the drawing.
    # Require the current reached mark to be the one that it checked.
    if b.d.declaration_headers.get(h) != [headers[0].m]:
        return None, None
    # A joint hover can merge identical notes from adjacent triggers.
    # If one copy disagrees, both are visible. Do not choose the last.
    if (len(part.words[0]) != len(part.words[1])
            or any(re.search(r"\bL[0-9]+(?::C[0-9]+)?\.$", w)
                   for seq in part.words for _, w in seq)):
        return None, None
    return part, label


def declaration(b, n, m):
    l = b.events[n]["place"]["local"]
    h, key = m.handle, m.binding
    v = b.v[l]
    if (m.role != "dot" or not m.hit or not h or m.endpoints != (h, None)
            or m.lane or m.line != m.end or m.line != written_row(b, n)
            or not b.d.on_branch(m) or b.binding(m, h) or h in b.d.chosen
            or m.column != b.d.columns.get(h) or not binding(b, key, l)
            or not re.fullmatch(quote(key.name) + "[₀-₉]*", m.column)
            or key not in b.d.declared[h] or len(b.d.declared[h]) < 2
            or v["guard_ref"] or not v["user"] or not v.get("pattern")):
        return
    debug = only(r for r in v.get("names", ()) if r["place"] == b.events[n]["place"])
    if not debug or debug["name"] != key.name or debug["source"] != v["source"]:
        return
    src, pat = v["source"], v["pattern"]
    if (src["macros"] or pat["macros"] or src["span"] != src["callsite"]
            or pat["span"] != pat["callsite"]
            or not pat["span"][0] <= src["span"][0] <= key.start < key.stop <= src["span"][1] <= pat["span"][1]):
        return
    for alt in b.d.declared[h]:
        if (alt.name != key.name or (alt.start, alt.stop) not in b.d.tokens[h]
                or b.d.source[alt.start:alt.stop].decode() != alt.name):
            return
        if alt != key and any(s.get("ends_slot") == alt.local and s["line"] == m.line
                              for s in b.d.bodies[alt.body]["sites"].values()):
            return
    return key


def initializer(b, w, key, n):
    e = b.events[w]
    site = b.site(w)
    v = b.v[key.local]
    if (e["place"] != b.events[n]["place"] or e["k"] not in ("Assignment", "CallResult")
            or erased(e["type"]) != v["ty"] or site["macros"] or site["span"] != site["callsite"]
            or not from_entry(b, e["at"][0])):
        return
    if enclosure(b, w, n):
        return True
    a, z = b.site(n)["span"]
    x, y = site["span"]
    pat = tuple(v["pattern"]["span"])
    if pat[0] <= x <= key.start < key.stop <= y <= pat[1] < a:
        arm = only(r for r in b.d.hir["leg"] if r[4] == b.owner and r[-1] == "match"
                   and r[11:13] == pat and pat[1] < r[0] < a < z == r[1])
        if arm and only(r for r in b.d.hir["arm"] if r == arm[:4]):
            return True
    # Lowered while bodies can have both outer and inner HIR blocks
    # ending on the same brace.
    cycle = only(r for r in b.d.hir["cycle"] if r[4] == b.owner and r[0] < pat[0] and r[1] == z)
    if not cycle:
        return
    stmt = only(r for r in b.d.hir["let"] if r[4:6] == pat and r[0] <= x < y <= r[1] < a)
    if not stmt:
        return
    leg = only(r for r in b.d.hir["leg"] if r[4] == b.owner and r[-1] == "if" and r[7:9] == cycle[:2]
               and r[0] < stmt[0] < stmt[1] < a < z == r[1])
    return (leg and only(r for r in b.d.hir["block"] if r[:2] == leg[:2])
            and not any(leg[0] < r[0] < stmt[0] < stmt[1] < r[1] < z for r in b.d.hir["block"]))


def asserted(b, w, n):
    """The only bypass of this brace is an assertion failure that cannot return."""
    first = b.events[w]["at"][0]
    last = b.events[n]["at"][0]
    if first == last or not from_entry(b, last):
        return
    k = first
    seen = set()
    while k not in seen and k != last:
        seen.add(k)
        bb = b.blocks[k]
        if (not bb["real"] or bb["cleanup"] or not bb["checked"]
                or bb["targets"] != bb["checked_targets"] or bb.get("invalid")):
            return
        normal = [j for j, _ in bb["targets"] if not b.blocks[j]["cleanup"]]
        if len(normal) == 1:
            if k == first and b.events[w].get("successor") not in (None, [normal[0], 0]):
                return
            parent, k = k, normal[0]
        elif len(normal) == 2 and last in normal:
            fail = only(j for j in normal if j != last)
            if fail is None:
                return
            block = b.blocks[fail]
            if (not block["real"] or not block["checked"] or block["cleanup"]
                    or block.get("callee") != "core::panicking::assert_failed"
                    or any(not b.blocks[j]["cleanup"] for j, _ in block["targets"])):
                return
            branch = decision(b, k, last)
            other = decision(b, k, fail)
            if (not branch or not other or branch[0][:2] != ("bool", True)
                    or other[0][:2] != ("bool", False)):
                return
            parent, k = k, last
        else:
            return
        if {p for p, _ in b.pred.get((k, 0), ())} != {parent}:
            return
    return k == last and len(normal) == 2


def proof(b, ends, t):
    n = ends[0]
    m = t.m
    key = declaration(b, n, m)
    if not key:
        return
    init = only(j for j in b.defs[key.local] if initializer(b, j, key, n))
    if init is None or any(contrary(b, j) for j in ends):
        return
    if complete(b, init, ends):
        # Ordinary single-write declarations with a single end and
        # one matching name already have a lexical enclosure rule.
        if (len(ends) == 1 and len(b.defs[key.local]) == 1 and key.name == m.column
                and enclosure(b, init, n)):
            return
    elif len(ends) != 1 or not asserted(b, init, n):
        return
    via = [init]
    from rv3_contact import declaration_name
    display = declaration_name(b, key, m.handle, m.column)
    if not display:
        return
    name = quote(display)
    claims = []
    for j in ends:
        cases = outcomes(b, b.events[j]["at"][0])
        for c in cases:
            branch = b.blocks[c[2]]
            if ([c[3], 0] not in branch["targets"] or [c[3], 0] not in branch["checked_targets"]
                    or c[3] in branch["invalid"]):
                return
            pair = decision(b, *c[2:4])
            if not pair or pair[0] != c:
                return
            via.extend(pair[1])

        def selected(mark, seq, pos, count):
            heading = seq[pos][0]
            if heading == "On this path, " or len(ends) > 1 and not heading:
                return False
            if len(ends) > 1 and any(check_path(b, other, mark, heading) for other in ends if other != j):
                return False
            return check_path(b, j, mark, heading)

        hit = t.match(name + r" goes out of scope\.", name + r" (?:leaves|goes out of) scope\.", context=selected)
        if not hit:
            return
        headings = []
        for seq, (pos, _) in zip(t.words, hit[1:], strict=True):
            if (seq.count(seq[pos]) != 1
                    or sum(w in (display+" goes out of scope.", display+" leaves scope.") for _, w in seq) != len(ends)):
                return
            headings.append(seq[pos][0])
        if headings[0] != headings[1] or hit in claims:
            return
        claims.append(hit)
    return claims, via


def run(b):
    for l in {b.events[n]["place"]["local"] for n in b.kind["ScopeEnd"] if not b.reasons[n]}:
        if not any(t.m.role == "dot" and len(b.d.declared[t.m.handle]) > 1 for t in b.participants[l]):
            continue
        ends = [j for j in b.kind["ScopeEnd"] if b.events[j]["place"]["local"] == l]
        if (len(ends) not in (1, 2) or any(not endpoint(b, j) or b.reasons[j] for j in ends)
                or len({tuple(b.site(j)["span"]) for j in ends}) != 1
                or len({written_row(b, j) for j in ends}) != 1
                or any(routes(b.d, b.raw).origins(b.events[j]["at"]) != {None} for j in ends)):
            continue
        found = only(p for t in b.participants[l] if (p := proof(b, ends, t)))
        if found:
            hits, via = found
            for n, hit in zip(ends, hits, strict=True):
                b.record([n], [hit], "closing brace of a declaration on a reused column", via=via)
