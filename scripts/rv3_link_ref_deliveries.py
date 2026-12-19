"""A reborrow delivered to a particular reassignment in a condition or loop.

The reference receipt names the result of the write, not its lender.
Require the private Ref -> Move -> Use chain and the resolved lhs token.
Use the test's own HIR span when the assignment precedes its branch.
"""
from rv3_contact import anchors, on_site, resolved_use
from rv3_inventory import loc
from rv3_link_branch_products import condition, record
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, clause
from rv3_link_staged_receipts import prepare, staged
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import cycle, lowered, outcomes, written_row


def edge(b, cases, span, answer):
    return only(c for c in cases if c[:2] == ("bool", answer)
                and b.sites[loc(b.blocks[c[2]]["end"])]["span"] == list(span))


def selects(b, cases, x, y):
    return only(c for c in cases if c[:2] == ("variant", "Some") and c[4] is not None
                and x <= b.site(c[4])["span"][0] < b.site(c[4])["span"][1] <= y)


def header(b, m, edit, cases):
    x, y = edit[:2]
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and m.lane == f"{h[5]}.{h[6]}"
               and h[7] <= x < y <= h[8] and y <= h[0])
    if not leg:
        return
    if leg[-1] == "match":
        g = only(h for h in b.d.hir["guard"] if h[4:7] == leg[4:7] and h[7:11] == leg[11:15]
                 and h[0] <= x < y <= h[1] <= leg[0] and h[2] == m.line == h[3])
        return g and selects(b, cases, leg[7], leg[11])
    if leg[-1] == "if" and leg[6] == 0 and leg[11] <= x < y <= leg[12]:
        op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "binary"
                  and h[:2] == leg[11:13] and h[10] <= x < y <= h[11]
                  and b.d.source[h[7]:h[10]].strip() == b"&&")
        return op and (selects(b, cases, *op[6:8]) or edge(b, cases, op[6:8], True))


def selected(b, i, m, edit, cases, cue):
    x, y = edit[:2]
    if not m.lane:
        if cue == "On each pass, ":
            leg = only(h for h in b.d.hir["lowered"] if h[4] == b.owner and h[-2:] == ("iteration", "Some")
                       and h[0] < x < y < h[1])
            return (leg and dot(b, i, m) and only(c for c in cases if lowered(b, c, "ForLoop")
                                                  and c[1] == "Some" and c[4] is not None
                                                  and leg[7] <= b.site(c[4])["span"][0] < leg[0]))
        # Two writes can occupy the same dot on a compact if/else.
        leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[0] <= x < y <= h[1]
                   and h[-1] in ("if", "else") and h[9] == m.line == h[10])
        if not leg or not dot(b, i, m):
            return
        other = only(h for h in b.d.hir["leg"] if h[4:6] == leg[4:6] and h[7:15] == leg[7:15]
                     and {leg[-1], h[-1]} == {"if", "else"})
        p = b.events[i]["place"]
        sibling = only(k for k in b.defs[p["local"]] if k != i and b.events[k]["place"] == p
                       and written_row(b, k) == m.line)
        return (other and sibling is not None and other[0] <= b.site(sibling)["span"][0]
                < b.site(sibling)["span"][1] <= other[1]
                and (cue == "In the else branch, ") == (leg[-1] == "else")
                and edge(b, cases, leg[11:13], leg[-1] == "if"))
    if not any(s.handle == m.handle and s.lane == m.lane and s.role == "branch_line"
               and s.line <= m.line <= s.end for s, _ in b.d.strokes):
        return
    if header(b, m, edit, cases):
        return True
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[0] < x < y < h[1])
    if (not loop or not cycle(b, b.events[i]["at"][0]) or not on_site(b, i, m)
            or not cue.startswith("On each pass")):
        return
    first = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == loop[:2]
                 and h[-1] == "if" and h[6] == 0 and h[0] < x < y < h[1])
    if not first or not only(c for c in cases if c[0] == "variant" and c[4] is not None
                             and first[11] <= b.site(c[4])["span"][0] < b.site(c[4])["span"][1] <= first[12]):
        return
    lane = f"{loop[5]}.0"
    if m.lane == lane:
        return cue == "On each pass, "
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] in ("if", "else")
               and first[0] < h[7] < h[0] < x < y < h[1] <= h[8] < first[1]
               and m.lane == f"{lane}/{h[5]}.{h[6]}")
    return leg and cue.startswith("On each pass where ") and edge(b, cases, leg[11:13], leg[-1] == "if")


def column_proof(b, m, l):
    key = m.binding
    if (not key or key.local != l or key.body != b.body
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return False
    if anchored(b, m):
        return True
    # A for binding may have no declaration token in this column.
    # Require its lowering, pattern and all uses of that binding.
    pat = b.v[l].get("pattern")
    if (not pat or pat["lowering"] != ["Desugaring(ForLoop)"] or m.lane
            or not pat["span"][0] <= key.start < key.stop <= pat["span"][1]
            or not only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:2] == tuple(pat["callsite"]))):
        return False
    uses = {h[:2] for h in b.d.hir["use"] if h[4:7] == (b.owner, key.start, key.stop) and h[-1] == key.name}
    return len(uses) > 1 and uses == b.d.tokens[m.handle]


def deliveries(b, i, j, a, n, edit, what):
    p = b.events[i]["place"]
    l = p["local"]
    cases = outcomes(b, b.events[i]["at"][0])
    if (not cases or any(b.events[k]["at"][0] != b.events[i]["at"][0] for k in (n, a, j))
            or b.events[n]["place"]["projection"] != ["deref"] or b.events[i]["unsize_slice"]
            or not b.reaches(a, j) or edit[7] >= edit[10]):
        return
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        if (not column_proof(b, m, l) or m.endpoints != (m.handle, None) or m.line != m.end
                or key.name != name or m.symbols[0].partition("@")[0] != name
                or edit[6:8] not in b.d.tokens[m.handle]
                or not only(h for h in b.d.hir["use"] if h[:2] == edit[6:8]
                            and h[4:7] == (b.owner, key.start, key.stop) and h[-1] == name)
                or any(m.line != written_row(b, k) for k in (n, a, j, i))):
            continue
        src = b.events[n]["place"]["local"]
        direct = b.root(src)
        text = what
        if direct:
            if not resolved_use(b, src, list(edit[10:12]), True):
                continue
            if what == "an immutable reference":
                text = "an immutable reborrow through " + direct
        hit = t.match(quote(f"{name} now holds {text}."), quote(f"{name} gets {text}."),
                      context=lambda mark, seq, start, size: condition(b, i, mark, seq[start][0]))
        cue = agreement(t, hit)
        if (not cue or cue == "On this path, " or not selected(b, i, m, edit, cases, cue)
                or not all(condition(b, k, m, cue) for k in (n, a, j))
                or any(k != i and b.events[k]["place"] == p and written_row(b, k) == m.line
                       and condition(b, k, m, cue) for k in b.defs[l])):
            continue
        hits = [hit]
        if direct and what == "a mutable reference":
            lender = clause(t, cue, quote(f"{name} receives {what} to *{direct}."),
                            quote(f"Store {what} to *{direct} in {name}."))
            if not lender:
                continue
            hits.append(lender)
        yield hits, bool(direct)


def ref_deliveries(b):
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        proof = prepare(b, i)
        if not proof:
            continue
        j, a, edit = proof
        if b.events[a]["op"] != "Ref":
            continue
        shape = staged(b, i, a, edit)
        if not shape:
            continue
        _, what, (n,) = shape
        read = only(deliveries(b, i, j, a, n, edit, what))
        if read:
            hits, direct = read
            ids = [i, j, a] if direct else [i, j]
            record(b, ids, hits, "staged reference delivered at the selected write", [n, a])
